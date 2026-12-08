use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::post;
use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::platform::models::{PlatformEvent, RunFailureEvent};
use crate::platform::tests::helpers::{drain_webhook, receive_webhook};
use crate::platform::tests::test_types::{StoredRunKindTestCase, WebhookReceiver, WebhookState};
use crate::runs::models::{RunKind, RunOutcome, RunTrigger, RunTriggerKind};
use crate::store::main::append_control_event::append_control_event;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlEvent, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::webhooks::main::connect_webhook::connect_webhook;
use crate::webhooks::models::WebhookSource;

#[test]
fn given_a_job_group_run_failure_stored_as_group_when_delivered_then_it_reads_as_job_group() {
    let test_cases = [
        StoredRunKindTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_run_kind: "job_group",
        },
        StoredRunKindTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_run_kind: "job_group",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let failure = RunFailureEvent {
                run_id: Uuid::now_v7(),
                run_kind: RunKind::JobGroup,
                job_key: Some("daily_job_group".into()),
                location_id: location,
                target: "development".into(),
                outcome: RunOutcome::Failed,
                url: None,
                trigger: RunTrigger {
                    kind: RunTriggerKind::Manual,
                    name: None,
                    person: None,
                },
                started_at: None,
                ended_at: None,
                duration_ms: None,
                error: None,
                failed_nodes: Vec::new(),
                failed_node_count: 0,
                failed_audits: Vec::new(),
                failed_audit_count: 0,
                succeeded_node_count: 0,
                skipped_nodes: Vec::new(),
                skipped_node_count: 0,
                upstream_skipped_node_count: 0,
                root_failures: Vec::new(),
                root_failure_count: 0,
                skipped_versions: Vec::new(),
            };
            let mut payload = json!({"platform": PlatformEvent::RunFailed(Box::new(failure))});
            assert_eq!(payload["platform"]["run_kind"], "job_group");
            payload["platform"]["run_kind"] = json!("group");
            let stored = Uuid::now_v7();
            let transaction = begin(store, TransactionMode::Write).await.expect("write");
            let (transaction, _) = append_control_event(
                transaction,
                ControlEvent {
                    event_id: stored,
                    invocation_id: "platform/stored-run-kind".into(),
                    event_type: "platform_run_failed",
                    producer: "platform",
                    occurred_at: Utc::now(),
                    run_id: None,
                    payload,
                },
            )
            .await
            .expect("an event an earlier release stored");
            commit(transaction).await.expect("stored");

            let state = Arc::new(Mutex::new(WebhookState {
                status: 204,
                requests: Vec::new(),
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("webhook listener");
            let endpoint = format!("http://{}/events", listener.local_addr().expect("address"));
            let app = Router::new()
                .route("/events", post(receive_webhook))
                .with_state(WebhookReceiver {
                    state: state.clone(),
                    delivered: tokio::sync::watch::channel(0).0,
                });
            let (http_stop, http_shutdown) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async {
                        drop(http_shutdown.await);
                    })
                    .await
            });
            let sink = connect_webhook(&endpoint, WebhookSource::Platform).expect("webhook");
            drain_webhook(store, &sink).await;

            let delivered = state.lock().expect("receiver").requests.clone();
            let event = delivered
                .iter()
                .find(|event| event.event_id == stored)
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the stored run failure is delivered: {delivered:?}",
                        test_case.description
                    )
                });
            let PlatformEvent::RunFailed(read) = &event.payload.platform else {
                panic!(
                    "{}: a run failure: {:?}",
                    test_case.description, event.payload.platform
                );
            };
            assert_eq!(
                read.run_kind,
                RunKind::JobGroup,
                "{}",
                test_case.description
            );
            assert_eq!(
                serde_json::to_value(&event.payload.platform).expect("event")["run_kind"],
                test_case.expected_run_kind,
                "{}: it reads as a job group",
                test_case.description
            );
            http_stop.send(()).expect("stop receiver");
            server.await.expect("server task").expect("server stopped");
            close_test_store(fixture).await;
        });
    }
}
