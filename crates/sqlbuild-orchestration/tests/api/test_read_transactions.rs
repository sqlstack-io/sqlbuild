//! Person reads authorize and read in one read transaction, never queue behind writers, and never answer without their audit record.

use std::time::Duration;

use reqwest::{StatusCode, header};
use serde_json::Value;

use crate::api::models::{ApiAuthentication, HumanLogin};
use crate::api::tests::helpers::{start_api_with_authentication, stop_api};
use crate::api::tests::test_types::ReadTransactionTestCase;
use crate::credentials::models::{BuiltinRole, RoleAssignmentRequest};
use crate::credentials::tests::role_helpers::{assign, role_fixture};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::{begin::begin, commit::commit, migrate_store::migrate_store};
use crate::store::models::TransactionMode;
use crate::store::tests::fault_helpers::{install_fault, remove_fault};
use crate::store::tests::fault_types::TransactionFault;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::tls::main::client_builder::client_builder;

#[test]
fn given_person_reads_when_roles_change_audits_fail_or_a_writer_holds_the_store_then_reads_stay_authorized_audited_and_unqueued()
 {
    let test_cases = [
        ReadTransactionTestCase {
            description: "SQLite read transactions",
            backend: Backend::Sqlite,
        },
        ReadTransactionTestCase {
            description: "PostgreSQL read transactions",
            backend: Backend::Postgres,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut orders = snapshot(roles.location_id);
            orders.generation = 2;
            publish_snapshot(store, &orders)
                .await
                .expect("orders snapshot");
            let api = start_api_with_authentication(
                store,
                ApiAuthentication {
                    login: HumanLogin::Password("https://control.example.com".into()),
                    ..ApiAuthentication::default()
                },
            )
            .await;
            let client = client_builder().build().expect("HTTP client");
            let runs = format!(
                "{}/api/control/locations/{}/targets/development/runs",
                api.url, roles.location_id
            );
            let read = |bearer: &str| {
                client
                    .get(&runs)
                    .header(header::HOST, "control.example.com")
                    .header(header::COOKIE, format!("__Host-sqb-session={bearer}"))
                    .send()
            };
            let viewer = |revoke| RoleAssignmentRequest {
                principal_id: roles.member_id,
                role: BuiltinRole::Viewer.into(),
                location_id: Some(roles.location_id),
                target: None,
                revoke,
            };

            // The member's own role covers one node, so listing the target is refused and audited.
            let refused = read(&roles.member.bearer).await.expect("refused read");
            assert_eq!(
                refused.status(),
                StatusCode::FORBIDDEN,
                "{}",
                test_case.description
            );

            // A denial whose audit record cannot be written is still never an answer with data.
            let fault = TransactionFault {
                description: "denial requires durable audit",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "WHEN NEW.action='authorization.denied'",
                sqlite_body: "SELECT RAISE(ABORT, 'synthetic denial audit failure')",
                postgres_body: "RAISE EXCEPTION 'synthetic denial audit failure'",
            };
            install_fault(store, &fault).await;
            let unaudited = read(&roles.member.bearer).await.expect("unaudited denial");
            assert_eq!(
                unaudited.status(),
                StatusCode::INTERNAL_SERVER_ERROR,
                "{}: a denial without its audit record fails",
                test_case.description
            );
            assert!(
                unaudited.json::<Value>().await.expect("error body")["error"].is_string(),
                "{}: and carries no runs",
                test_case.description
            );
            remove_fault(store, &fault).await;

            // A role granted then revoked between two requests: the second is refused.
            assign(store, (&roles.context, &roles.administrator), viewer(false)).await;
            let granted = read(&roles.member.bearer).await.expect("granted read");
            assert_eq!(
                granted.status(),
                StatusCode::OK,
                "{}",
                test_case.description
            );
            assign(store, (&roles.context, &roles.administrator), viewer(true)).await;
            let revoked = read(&roles.member.bearer).await.expect("revoked read");
            assert_eq!(
                revoked.status(),
                StatusCode::FORBIDDEN,
                "{}: a revoked role is never used for a later read",
                test_case.description
            );

            // A read is answered while a writer holds the store, before that writer commits: reads
            // take no turn behind writers. The bound only stops a queued read from hanging the test.
            let writer = begin(store, TransactionMode::Write).await.expect("writer");
            let during =
                tokio::time::timeout(Duration::from_secs(20), read(&roles.administrator.bearer))
                    .await
                    .unwrap_or_else(|_| {
                        panic!(
                            "{}: the read queued behind the writer",
                            test_case.description
                        )
                    })
                    .expect("read beside a writer");
            assert_eq!(during.status(), StatusCode::OK, "{}", test_case.description);
            commit(writer).await.expect("writer commits after the read");

            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
