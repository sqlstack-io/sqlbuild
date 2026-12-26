use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use chrono::{Duration, Utc};
use dagnet_auth::credentials::constants::MAX_KEY_OVERLAP_MINUTES;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::locations::create_location::create_location;
use dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::main::tokens::revoke_token::revoke_token;
use dagnet_auth::credentials::main::tokens::rotate_token::rotate_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use uuid::Uuid;

use crate::authorization::tests::helpers::{location_state, security_event_count, stored_hashes};
use crate::authorization::tests::test_types::{
    CredentialTestCase, TokenOverlapTestCase, TransactionFault,
};
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::terminal_helpers::finish;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_scoped_tokens_when_revoked_or_the_run_ends_then_all_replicas_reject_them_and_audit_failure_rolls_back()
 {
    let test_cases = [
        CredentialTestCase {
            description: "SQLite credential lifecycle and atomic audit",
            backend: Backend::Sqlite,
            expected_hash_length: 64,
        },
        CredentialTestCase {
            description: "PostgreSQL credential lifecycle and atomic audit",
            backend: Backend::Postgres,
            expected_hash_length: 64,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let replica = second_store(store).await;
            assert_eq!(
                security_event_count(&replica)
                    .await
                    .expect("initial revision"),
                0
            );
            let context = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: Some("127.0.0.1".parse().expect("loopback")),
            };
            let mut transaction = begin(store, TransactionMode::Write)
                .await
                .expect("predecessor");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/token_rotation.sql");
            let sql = std::fs::read_to_string(path).expect("DuckShop historical token");
            for statement in sql.split(';').map(str::trim).filter(|sql| !sql.is_empty()) {
                (transaction, _) = query(transaction, statement, vec![])
                    .await
                    .expect("synthetic historical token");
            }
            commit(transaction).await.expect("predecessor committed");
            assert!(
                rotate_token(
                    store,
                    &context,
                    (
                        Uuid::parse_str("00000000-0000-4000-8000-000000000032")
                            .expect("synthetic token identity"),
                        0
                    )
                )
                .await
                .is_err(),
                "archived-location credentials cannot be rotated"
            );
            assert_eq!(stored_hashes(&replica).await.len(), 1);
            let fault = TransactionFault {
                description: "security audit failure",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT,'injected audit failure')",
                postgres_body: "RAISE EXCEPTION 'injected audit failure'",
            };
            let insertion_fault = TransactionFault {
                description: "replacement issuance failure",
                table: "sqb_access_tokens",
                ..fault
            };
            let rotation_audit_fault = TransactionFault {
                description: "rotation linkage audit failure",
                condition: "WHEN NEW.action='token.rotated'",
                ..fault
            };
            install_fault(store, &fault).await;
            assert!(
                create_principal(store, &context, "orders-ci")
                    .await
                    .is_err()
            );
            assert!(create_location(store, "orders", &context).await.is_err());
            assert_eq!(location_state(&replica).await, (1, 0));
            remove_fault(store, &fault).await;
            create_principal(store, &context, "orders-ci")
                .await
                .expect("principal creation and audit rolled back together");
            let location_id = create_location(store, "orders", &context)
                .await
                .expect("location");
            assert_eq!(location_state(&replica).await, (2, 1));
            let scopes = [CredentialScope::Location { location_id }];
            let expiry = Utc::now() + Duration::hours(1);
            for scope in scopes {
                let issued = issue_token(store, &context, scope, expiry)
                    .await
                    .expect("issue scoped token");
                assert_eq!(
                    authenticate_token(&replica, &issued.bearer)
                        .await
                        .expect("replica verifies"),
                    Some(issued.identity.clone())
                );
                assert!(
                    !format!("{issued:?}").contains(&issued.bearer),
                    "debug output redacts secrets"
                );
                let replacement = ["0", "1"][usize::from(issued.bearer.ends_with('0'))];
                let tampered =
                    format!("{}{replacement}", &issued.bearer[..issued.bearer.len() - 1]);
                for invalid in [
                    &tampered,
                    "",
                    "not-a-token",
                    &format!("{}.{}", Uuid::now_v7(), "0".repeat(64)),
                ] {
                    assert!(
                        authenticate_token(&replica, invalid)
                            .await
                            .expect("invalid credential")
                            .is_none()
                    );
                }
                let revision = security_event_count(&replica)
                    .await
                    .expect("before rotation");
                let count = stored_hashes(store).await.len();
                for failure in [&fault, &insertion_fault, &rotation_audit_fault] {
                    install_fault(store, failure).await;
                    assert!(
                        rotate_token(store, &context, (issued.identity.token_id, 0))
                            .await
                            .is_err()
                    );
                    remove_fault(store, failure).await;
                    assert_eq!(
                        authenticate_token(&replica, &issued.bearer)
                            .await
                            .expect("old credential survives rollback"),
                        Some(issued.identity.clone())
                    );
                    assert_eq!(stored_hashes(&replica).await.len(), count);
                    assert_eq!(
                        security_event_count(&replica)
                            .await
                            .expect("rollback revision"),
                        revision
                    );
                }
                let (first, second) = tokio::join!(
                    rotate_token(store, &context, (issued.identity.token_id, 0)),
                    rotate_token(&replica, &context, (issued.identity.token_id, 0)),
                );
                assert_ne!(
                    first.is_ok(),
                    second.is_ok(),
                    "concurrent rotations have exactly one winner"
                );
                let rotated = first.or(second).expect("rotation winner");
                assert_eq!(rotated.identity.scope, issued.identity.scope);
                assert_eq!(rotated.identity.expires_at, issued.identity.expires_at);
                assert_ne!(rotated.identity.token_id, issued.identity.token_id);
                assert_ne!(rotated.bearer, issued.bearer);
                assert!(
                    authenticate_token(&replica, &issued.bearer)
                        .await
                        .expect("old token revoked atomically")
                        .is_none()
                );
                assert_eq!(
                    authenticate_token(store, &rotated.bearer)
                        .await
                        .expect("replacement authenticates"),
                    Some(rotated.identity.clone())
                );
                assert_eq!(stored_hashes(&replica).await.len(), count + 1);
                let (transaction, audits) = query(begin(store, TransactionMode::Read).await.expect("read audit"),
                    "SELECT before_json, after_json FROM sqb_security_audit WHERE action='token.rotated'", vec![]).await.expect("rotation audit");
                commit(transaction).await.expect("audit read");
                let linked = audits
                    .iter()
                    .filter(|audit| {
                        audit["before_json"]["token_id"]
                            == serde_json::json!(issued.identity.token_id)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(linked.len(), 1, "one committed rotation");
                let audit = linked[0];
                assert_eq!(audit["before_json"], serde_json::json!(issued.identity));
                let mut expected_after = serde_json::json!(rotated.identity);
                expected_after["old_token_stops_at"] = serde_json::Value::Null;
                assert_eq!(audit["after_json"], expected_after);
                let issued = rotated;
                let revision = security_event_count(&replica)
                    .await
                    .expect("before revocation");
                {
                    let failure = &fault;
                    install_fault(store, failure).await;
                    assert!(
                        revoke_token(store, &context, issued.identity.token_id)
                            .await
                            .is_err()
                    );
                    remove_fault(store, failure).await;
                    assert!(
                        authenticate_token(&replica, &issued.bearer)
                            .await
                            .expect("failed revocation rolled back")
                            .is_some()
                    );
                    assert_eq!(
                        security_event_count(&replica)
                            .await
                            .expect("rollback revision"),
                        revision
                    );
                }
                assert!(
                    revoke_token(store, &context, issued.identity.token_id)
                        .await
                        .expect("revoke")
                );
                assert_eq!(
                    security_event_count(&replica)
                        .await
                        .expect("committed revision"),
                    revision + 1
                );
                assert!(
                    !revoke_token(&replica, &context, issued.identity.token_id)
                        .await
                        .expect("retry revoke")
                );
                assert_eq!(
                    security_event_count(store)
                        .await
                        .expect("idempotent revision"),
                    revision + 1
                );
                assert!(
                    authenticate_token(&replica, &issued.bearer)
                        .await
                        .expect("revoked token")
                        .is_none()
                );
                assert!(
                    issue_token(store, &context, scope, Utc::now() - Duration::seconds(1))
                        .await
                        .is_err()
                );
                let stored = stored_hashes(store).await;
                assert!(
                    stored
                        .iter()
                        .all(|hash| hash.len() == test_case.expected_hash_length
                            && hash != &issued.bearer),
                    "{}",
                    test_case.description
                );
            }
            for scope in [
                CredentialScope::Location {
                    location_id: Uuid::now_v7(),
                },
                CredentialScope::Run {
                    run_id: Uuid::now_v7(),
                    claim_id: Uuid::now_v7(),
                },
            ] {
                assert!(
                    issue_token(store, &context, scope, expiry).await.is_err(),
                    "inactive scopes cannot acquire credentials"
                );
            }
            let published = publish_snapshot(store, &snapshot(location_id))
                .await
                .expect("snapshot");
            queue(
                store,
                &request((location_id, published.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let scope = CredentialScope::Run {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            };
            let issued = issue_token(store, &context, scope, expiry)
                .await
                .expect("mint claimed-run token");
            let rotated = rotate_token(store, &context, (issued.identity.token_id, 0))
                .await
                .expect("rotate claimed-run credential");
            assert_eq!(rotated.identity.scope, issued.identity.scope);
            assert_eq!(rotated.identity.expires_at, issued.identity.expires_at);
            assert!(
                authenticate_token(&replica, &issued.bearer)
                    .await
                    .expect("old run credential revoked")
                    .is_none()
            );
            let issued = rotated;
            assert_eq!(
                authenticate_token(&replica, &issued.bearer)
                    .await
                    .expect("worker token"),
                Some(issued.identity.clone())
            );
            assert!(
                issue_token(
                    store,
                    &context,
                    CredentialScope::Run {
                        run_id: claim.request.run_id,
                        claim_id: Uuid::now_v7()
                    },
                    expiry
                )
                .await
                .is_err()
            );
            finish(store, &lease, &claim).await;
            assert!(
                authenticate_token(&replica, &issued.bearer)
                    .await
                    .expect("terminal token expires immediately")
                    .is_none()
            );
            assert!(
                issue_token(store, &context, scope, expiry).await.is_err(),
                "a terminal claim cannot mint a new token"
            );
            assert!(
                rotate_token(store, &context, (issued.identity.token_id, 0))
                    .await
                    .is_err(),
                "a terminal claim cannot regain authority through rotation"
            );
            close_store(replica).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_location_token_rotated_with_an_overlap_when_both_are_used_then_both_work_until_the_old_one_is_revoked_or_its_overlap_ends()
 {
    let test_cases = [
        TokenOverlapTestCase {
            description: "SQLite: the overlap ends before the token expires",
            backend: Backend::Sqlite,
            remaining: Duration::hours(2),
            overlap_minutes: 30,
            expected_old_token_lasts: Duration::minutes(30),
        },
        TokenOverlapTestCase {
            description: "PostgreSQL: the overlap ends before the token expires",
            backend: Backend::Postgres,
            remaining: Duration::hours(2),
            overlap_minutes: 30,
            expected_old_token_lasts: Duration::minutes(30),
        },
        TokenOverlapTestCase {
            description: "SQLite: the token expires before the overlap ends",
            backend: Backend::Sqlite,
            remaining: Duration::minutes(10),
            overlap_minutes: 30,
            expected_old_token_lasts: Duration::minutes(10),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut transaction = begin(store, TransactionMode::Write)
                .await
                .expect("synthetic overlap");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../benchmarks/duckshop/edge_cases/orchestration/token_rotation_overlap.sql",
            );
            let sql = std::fs::read_to_string(path).expect("DuckShop overlapping token");
            for statement in sql.split(';').map(str::trim).filter(|sql| !sql.is_empty()) {
                (transaction, _) = query(transaction, statement, vec![])
                    .await
                    .expect("synthetic overlapping token");
            }
            commit(transaction)
                .await
                .expect("synthetic overlap committed");
            let overlapping =
                Uuid::parse_str("00000000-0000-4000-8000-000000000042").expect("synthetic token");
            let location_id = create_location(store, "orders", &context)
                .await
                .expect("location");
            let issued = issue_token(
                store,
                &context,
                CredentialScope::Location { location_id },
                Utc::now() + test_case.remaining,
            )
            .await
            .expect("location token");

            let synthetic = (
                rotate_token(store, &context, (overlapping, 0))
                    .await
                    .is_err(),
                revoke_token(store, &context, overlapping)
                    .await
                    .expect("revoke in overlap"),
            );
            let too_long = rotate_token(
                store,
                &context,
                (issued.identity.token_id, MAX_KEY_OVERLAP_MINUTES + 1),
            )
            .await
            .is_err();
            let started = Utc::now();
            let rotated = rotate_token(
                store,
                &context,
                (issued.identity.token_id, test_case.overlap_minutes),
            )
            .await
            .expect("rotate with an overlap");
            let finished = Utc::now();
            let during = (
                authenticate_token(store, &issued.bearer)
                    .await
                    .expect("old token"),
                authenticate_token(store, &rotated.bearer)
                    .await
                    .expect("new token"),
                rotate_token(store, &context, (issued.identity.token_id, 0))
                    .await
                    .is_err(),
            );
            let (transaction, audits) = query(
                begin(store, TransactionMode::Read)
                    .await
                    .expect("read audit"),
                "SELECT after_json FROM sqb_security_audit WHERE action='token.rotated'",
                vec![],
            )
            .await
            .expect("rotation audit");
            commit(transaction).await.expect("audit read");
            let stops_at: chrono::DateTime<Utc> =
                serde_json::from_value(audits[0]["after_json"]["old_token_stops_at"].clone())
                    .expect("old token stop time");
            let revoked = revoke_token(store, &context, issued.identity.token_id)
                .await
                .expect("revoke old token");
            let after = (
                authenticate_token(store, &issued.bearer)
                    .await
                    .expect("old token after revocation"),
                authenticate_token(store, &rotated.bearer)
                    .await
                    .expect("new token after revocation"),
            );

            assert_eq!(
                synthetic,
                (true, true),
                "{}: a token in its overlap can't be rotated again but can be revoked",
                test_case.description
            );
            assert!(
                too_long,
                "{}: the overlap is at most a day",
                test_case.description
            );
            assert_eq!(
                during,
                (
                    Some(issued.identity.clone()),
                    Some(rotated.identity.clone()),
                    true
                ),
                "{}: both tokens work, and the old one can't be rotated again",
                test_case.description
            );
            assert!(
                (started - Duration::seconds(1) + test_case.expected_old_token_lasts
                    ..=finished + Duration::seconds(1) + test_case.expected_old_token_lasts)
                    .contains(&stops_at),
                "{}: {stops_at}",
                test_case.description
            );
            assert_eq!(
                (revoked, after),
                (true, (None, Some(rotated.identity.clone()))),
                "{}: revoking the old token stops it at once",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
