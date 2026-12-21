//! Real durable audit pages retain clock-independent order, live permissions and atomic writes.

use crate::authorization::models::Action;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU16, Ordering},
};
use uuid::Uuid;

use crate::authorization::tests::test_types::{AuditTestCase, AuditWebhookReceiver};
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::webhooks::_helpers::delivery::deliver_webhook;
use crate::webhooks::main::connect_webhook::connect_webhook;
use crate::webhooks::models::WebhookSource;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::sessions::login_password::login_password;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::models::{AuditContext, PasswordAuthority, PasswordLogin};
use dagnet_server::access::main::read_security_audit::read_security_audit;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_security_audit_pages_when_clock_and_authority_change_then_commit_order_and_atomicity_hold()
{
    let test_cases = [
        AuditTestCase {
            description: "SQLite durable audit pages",
            backend: Backend::Sqlite,
            expected_page_length: 2,
        },
        AuditTestCase {
            description: "PostgreSQL durable audit pages",
            backend: Backend::Postgres,
            expected_page_length: 2,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend).await.expect("database");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let replica = second_store(store).await;
            let context = AuditContext {
                actor: "local-control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: Some("127.0.0.1".parse().expect("local peer")),
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let person = create_principal(store, &context, "orders-person")
                .await
                .expect("person");
            let mut sessions = Vec::new();
            for (principal, name) in [(admin, "orders-admin"), (person, "orders-person")] {
                set_password(
                    store,
                    &context,
                    PasswordAuthority::Operator(principal),
                    "orders-password-2026",
                )
                .await
                .expect("password");
                let PasswordLogin::Authenticated(session) =
                    login_password(store, &context, (name, "orders-password-2026"))
                        .await
                        .expect("login")
                else {
                    panic!("valid login");
                };
                sessions.push(session);
            }
            let admin_credentials = sessions[0].identity.principal_id;
            let ordinary_credentials = sessions[1].identity.principal_id;
            for role in [
                BuiltinRole::Viewer,
                BuiltinRole::Operator,
                BuiltinRole::Developer,
            ] {
                assert!(
                    assign_builtin_role::<Action>(
                        store,
                        (&context, sessions[0].identity.principal_id),
                        &RoleAssignmentRequest {
                            principal_id: person,
                            role: role.into(),
                            location_id: None,
                            target: None,
                            revoke: false,
                        }
                    )
                    .await
                    .expect("role assignment")
                );
                assert!(matches!(
                    read_security_audit::<Action>(
                        &replica,
                        (&context, ordinary_credentials),
                        ((0, None), 100)
                    )
                    .await,
                    Err(ControlError::Denied { .. })
                ));
            }
            let existing = read_security_audit::<Action>(
                store,
                (&context, admin_credentials),
                ((0, None), 100),
            )
            .await
            .expect("existing security facts");
            assert_eq!(
                existing
                    .iter()
                    .filter(|event| event.actor == format!("principal:{admin}"))
                    .map(|event| event.actor_name.as_deref())
                    .collect::<std::collections::BTreeSet<_>>(),
                [Some("orders-admin")].into(),
                "a principal actor is named"
            );
            assert!(
                existing
                    .iter()
                    .filter(|event| !event.actor.starts_with("principal:"))
                    .all(|event| event.actor_name.is_none()),
                "other actors keep only their actor text"
            );
            let upgraded = read_security_audit::<Action>(
                &replica,
                (&context, admin_credentials),
                ((0, None), 100),
            )
            .await
            .expect("replica audit");
            assert_eq!(
                upgraded
                    .iter()
                    .map(|event| event.event_id)
                    .collect::<Vec<_>>(),
                existing
                    .iter()
                    .map(|event| event.event_id)
                    .collect::<Vec<_>>(),
                "every replica pages security facts in the same commit order"
            );
            assert_eq!(
                upgraded
                    .iter()
                    .map(|event| event.storage_id)
                    .collect::<Vec<_>>(),
                (1..=upgraded.len() as i64).collect::<Vec<_>>()
            );
            let cursor = upgraded.last().expect("populated history").storage_id;
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../benchmarks/duckshop/edge_cases/orchestration/security_audit_order.json",
            );
            let inputs: Value = serde_json::from_str(
                &std::fs::read_to_string(path).expect("DuckShop clock fixture"),
            )
            .expect("clock inputs");
            let mut ids = Vec::new();
            for (index, timestamp) in inputs["occurred_at"]
                .as_array()
                .expect("clock steps")
                .iter()
                .enumerate()
            {
                let mut transaction = begin(store, TransactionMode::Write)
                    .await
                    .expect("append clock fact");
                transaction.now = timestamp
                    .as_str()
                    .expect("timestamp")
                    .parse::<DateTime<Utc>>()
                    .expect("clock value");
                let id = Uuid::now_v7();
                ids.push(id);
                let transaction = append_audit(
                    transaction,
                    &context,
                    (id, "audit.cursor_fixture"),
                    (
                        json!({"observation":index}),
                        json!(null),
                        json!({"recorded":true}),
                    ),
                )
                .await
                .expect("durable clock fact");
                commit(transaction).await.expect("commit clock fact");
            }
            let first = read_security_audit::<Action>(
                &replica,
                (&context, admin_credentials),
                ((cursor, None), 2),
            )
            .await
            .expect("first bounded page");
            assert_eq!(
                first.len(),
                test_case.expected_page_length,
                "{}",
                test_case.description
            );
            assert_eq!(
                first.iter().map(|event| event.event_id).collect::<Vec<_>>(),
                ids[..2]
            );
            assert!(first[0].occurred_at > first[1].occurred_at);
            assert_eq!(first[0].storage_id, cursor + 1);
            assert_eq!(first[1].storage_id, cursor + 2);
            assert_eq!(first[1].actor, context.actor);
            assert_eq!(first[1].granting_role, context.granting_role);
            assert_eq!(first[1].request_id, context.request_id);
            assert_eq!(first[1].ip_address.as_deref(), Some("127.0.0.1"));
            assert_eq!(first[1].scope_json, json!({"observation":1}));
            assert_eq!(first[1].before_json, json!(null));
            assert_eq!(first[1].after_json, json!({"recorded":true}));
            let last = read_security_audit::<Action>(
                store,
                (&context, admin_credentials),
                ((first[1].storage_id, None), 2),
            )
            .await
            .expect("strict continuation");
            assert_eq!(
                last.iter().map(|event| event.event_id).collect::<Vec<_>>(),
                ids[2..]
            );
            let newest = read_security_audit::<Action>(
                store,
                (&context, admin_credentials),
                ((cursor, Some(last[0].storage_id)), 100),
            )
            .await
            .expect("newest-first window");
            assert_eq!(
                newest
                    .iter()
                    .map(|event| event.event_id)
                    .collect::<Vec<_>>(),
                [ids[1], ids[0]],
                "both bounds are exclusive and the window reads newest first"
            );
            let cursor = last[0].storage_id;
            assert!(
                read_security_audit::<Action>(
                    store,
                    (&context, admin_credentials),
                    ((cursor, None), 100)
                )
                .await
                .expect("empty continuation")
                .is_empty()
            );
            for bounds in [((-1, None), 1), ((0, None), 0), ((0, None), 101)] {
                assert!(matches!(
                    read_security_audit::<Action>(store, (&context, admin_credentials), bounds)
                        .await,
                    Err(ControlError::Invalid(_))
                ));
            }
            let fault = TransactionFault {
                description: "audit append fails atomically",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'audit unavailable')",
                postgres_body: "RAISE EXCEPTION 'audit unavailable'",
            };
            install_fault(store, &fault).await;
            assert!(
                create_principal(store, &context, "orders-rollback")
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert!(
                read_security_audit::<Action>(
                    &replica,
                    (&context, admin_credentials),
                    ((cursor, None), 100)
                )
                .await
                .expect("failed audit did not publish")
                .is_empty()
            );
            create_principal(store, &context, "orders-rollback")
                .await
                .expect("failed principal did not persist");
            let after = read_security_audit::<Action>(
                store,
                (&context, admin_credentials),
                ((cursor, None), 100),
            )
            .await
            .expect("successful retry");
            assert_eq!(after.len(), 1);
            assert_eq!(after[0].storage_id, cursor + 1);
            let cursor = after[0].storage_id;
            let (left, right) = tokio::join!(
                create_principal(store, &context, "orders-concurrent"),
                create_principal(&replica, &context, "customers-concurrent"),
            );
            assert_ne!(
                left.expect("first concurrent append"),
                right.expect("second concurrent append")
            );
            let concurrent = read_security_audit::<Action>(
                store,
                (&context, admin_credentials),
                ((cursor, None), 100),
            )
            .await
            .expect("serialized writers");
            assert_eq!(
                concurrent
                    .iter()
                    .map(|event| event.storage_id)
                    .collect::<Vec<_>>(),
                vec![cursor + 1, cursor + 2]
            );
            assert!(
                concurrent
                    .iter()
                    .all(|event| event.action == "principal.created")
            );
            assert!(
                assign_builtin_role::<Action>(
                    store,
                    (&context, sessions[0].identity.principal_id),
                    &RoleAssignmentRequest {
                        principal_id: person,
                        role: BuiltinRole::Admin.into(),
                        location_id: None,
                        target: None,
                        revoke: false,
                    }
                )
                .await
                .expect("second administrator")
            );
            assert!(
                assign_builtin_role::<Action>(
                    store,
                    (&context, sessions[1].identity.principal_id),
                    &RoleAssignmentRequest {
                        principal_id: admin,
                        role: BuiltinRole::Admin.into(),
                        location_id: None,
                        target: None,
                        revoke: true,
                    }
                )
                .await
                .expect("live role revocation")
            );
            assert!(matches!(
                read_security_audit::<Action>(
                    &replica,
                    (&context, admin_credentials),
                    ((0, None), 100)
                )
                .await,
                Err(ControlError::Denied { .. })
            ));
            assert!(
                !read_security_audit::<Action>(
                    &replica,
                    (&context, ordinary_credentials),
                    ((0, None), 100)
                )
                .await
                .expect("replacement administrator reads audit")
                .is_empty()
            );
            close_store(replica).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_committed_security_facts_when_export_retries_then_only_successful_receipts_advance_commit_order()
 {
    let test_cases = [
        AuditTestCase {
            description: "SQLite durable audit export",
            backend: Backend::Sqlite,
            expected_page_length: 100,
        },
        AuditTestCase {
            description: "PostgreSQL durable audit export",
            backend: Backend::Postgres,
            expected_page_length: 100,
        },
    ];
    let scenario: Value = serde_json::from_str(
        &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../benchmarks/duckshop/edge_cases/orchestration/security_audit_delivery.json",
        ))
        .expect("delivery fixture"),
    )
    .expect("delivery scenario");
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend).await.expect("database");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "principal:orders-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: Some("127.0.0.1".parse().expect("peer")),
            };
            let mut expected = Vec::new();
            let count = scenario["events"].as_i64().expect("count");
            for first in (0..count).step_by(40) {
                let mut transaction = begin(store, TransactionMode::Write)
                    .await
                    .expect("audit action");
                for index in first..count.min(first + 40) {
                    // Deliberately decreasing event clocks must not change delivery order.
                    transaction.now = "2026-01-01T00:00:00Z"
                        .parse::<DateTime<Utc>>()
                        .expect("clock")
                        - chrono::TimeDelta::seconds(index);
                    let id = Uuid::now_v7();
                    expected.push(json!({"storage_id":index+1,"event_id":id,"occurred_at":transaction.now,
                    "actor":context.actor,"granting_role":context.granting_role,"request_id":context.request_id,
                    "ip_address":"127.0.0.1","action":scenario["action"],"scope_json":scenario["scope"],
                    "before_json":scenario["before"],"after_json":scenario["after"]}));
                    transaction = append_audit(
                        transaction,
                        &context,
                        (id, scenario["action"].as_str().expect("action")),
                        (
                            scenario["scope"].clone(),
                            scenario["before"].clone(),
                            scenario["after"].clone(),
                        ),
                    )
                    .await
                    .expect("append");
                }
                commit(transaction).await.expect("commit source actions");
            }
            let requests = Arc::new(Mutex::new(Vec::<Value>::new()));
            let status = Arc::new(AtomicU16::new(503));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("listener");
            let endpoint = format!(
                "http://audit:sample-password@{}/audit?token=sample-token",
                listener.local_addr().expect("address")
            );
            let app = Router::new()
                .route(
                    "/audit",
                    post(
                        |State(AuditWebhookReceiver { requests, status }): State<
                            AuditWebhookReceiver,
                        >,
                         headers: HeaderMap,
                         Json(event): Json<Value>| async move {
                            assert_eq!(
                                headers
                                    .get("Idempotency-Key")
                                    .expect("key")
                                    .to_str()
                                    .expect("text"),
                                event["event_id"].as_str().expect("event id")
                            );
                            requests.lock().expect("requests").push(event);
                            (
                                StatusCode::from_u16(status.load(Ordering::SeqCst))
                                    .expect("status"),
                                [(axum::http::header::LOCATION, "/audit")],
                            )
                        },
                    ),
                )
                .with_state(AuditWebhookReceiver {
                    requests: requests.clone(),
                    status: status.clone(),
                });
            let (stop, shutdown) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async {
                        drop(shutdown.await);
                    })
                    .await
            });
            let sink =
                connect_webhook(&endpoint, WebhookSource::SecurityAudit).expect("audit sink");
            assert!(!format!("{sink:?}").contains("sample-password"));
            assert!(deliver_webhook(store, &sink).await.is_err());
            assert_eq!(
                requests.lock().expect("requests").len(),
                1,
                "failure stops this page"
            );
            status.store(307, Ordering::SeqCst);
            assert!(
                deliver_webhook(store, &sink).await.is_err(),
                "never redirect audit facts"
            );
            assert_eq!(requests.lock().expect("requests").len(), 2);
            status.store(204, Ordering::SeqCst);
            let fault = TransactionFault {
                description: "lost security export acknowledgement",
                table: "sqb_security_audit_deliveries",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'test acknowledgement failure')",
                postgres_body: "RAISE EXCEPTION 'test acknowledgement failure'",
            };
            install_fault(store, &fault).await;
            assert!(deliver_webhook(store, &sink).await.is_err());
            remove_fault(store, &fault).await;
            let replica = second_store(store).await;
            let restarted =
                connect_webhook(&endpoint, WebhookSource::SecurityAudit).expect("restart");
            assert_eq!(
                deliver_webhook(&replica, &restarted)
                    .await
                    .expect("first bounded page"),
                test_case.expected_page_length,
                "{}",
                test_case.description
            );
            assert_eq!(
                deliver_webhook(&replica, &restarted)
                    .await
                    .expect("remaining page"),
                5
            );
            assert_eq!(
                deliver_webhook(&replica, &restarted)
                    .await
                    .expect("durable cursor"),
                0
            );
            // Identical endpoint, independent platform stream: security cursor grants no authority.
            let platform =
                connect_webhook(&endpoint, WebhookSource::Platform).expect("platform sink");
            assert_eq!(
                deliver_webhook(&replica, &platform)
                    .await
                    .expect("independent cursor"),
                0
            );
            {
                let received = requests.lock().expect("requests");
                assert_eq!(received.len(), expected.len() + 3);
                assert_eq!(received[0], expected[0]);
                assert_eq!(received[1], expected[0]);
                assert_eq!(
                    received[2], expected[0],
                    "lost acknowledgement retains full identity"
                );
                assert_eq!(
                    received[3..],
                    expected,
                    "every field survives; storage order beats clocks"
                );
            }
            stop.send(()).expect("stop receiver");
            server
                .await
                .expect("receiver task")
                .expect("receiver stopped");
            close_store(replica).await;
            close_test_store(fixture).await;
        });
    }
}
