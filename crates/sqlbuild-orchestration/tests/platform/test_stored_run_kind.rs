use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::post;
use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::tests::helpers::{
    JOB_GROUP_RUN, drain_webhook, receive_webhook, stored_run_failure, stored_version_skipped,
};
use crate::platform::tests::test_types::{StoredRunKindTestCase, WebhookReceiver, WebhookState};
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::main::append_control_event::append_control_event;
use crate::webhooks::main::connect_webhook::connect_webhook;
use crate::webhooks::models::WebhookSource;
use dagnet_server::events::models::ControlEvent;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_job_group_events_stored_with_the_old_spelling_when_delivered_then_they_read_with_the_new()
{
    let test_cases = [
        StoredRunKindTestCase {
            description: "SQLite: a run failure stored with run_kind group",
            backend: Backend::Sqlite,
            stored: (stored_run_failure, "run_kind", "run_kind", json!("group")),
            expected_field: ("run_kind", json!("job_group")),
        },
        StoredRunKindTestCase {
            description: "PostgreSQL: a run failure stored with run_kind group",
            backend: Backend::Postgres,
            stored: (stored_run_failure, "run_kind", "run_kind", json!("group")),
            expected_field: ("run_kind", json!("job_group")),
        },
        StoredRunKindTestCase {
            description: "SQLite: a skipped version stored with group_run_id",
            backend: Backend::Sqlite,
            stored: (
                stored_version_skipped,
                "job_group_run_id",
                "group_run_id",
                json!(JOB_GROUP_RUN),
            ),
            expected_field: ("job_group_run_id", json!(JOB_GROUP_RUN)),
        },
        StoredRunKindTestCase {
            description: "PostgreSQL: a skipped version stored with group_run_id",
            backend: Backend::Postgres,
            stored: (
                stored_version_skipped,
                "job_group_run_id",
                "group_run_id",
                json!(JOB_GROUP_RUN),
            ),
            expected_field: ("job_group_run_id", json!(JOB_GROUP_RUN)),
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
            let (event_of, new_key, old_key, old_value) = test_case.stored;
            let event = event_of(location);
            let event_type = event.event_type();
            let mut platform = serde_json::to_value(&event).expect("event");
            let fields = platform.as_object_mut().expect("an object");
            fields.remove(new_key).expect("the renamed field");
            fields.insert(old_key.into(), old_value);
            let stored = Uuid::now_v7();
            let transaction = begin(store, TransactionMode::Write).await.expect("write");
            let (transaction, _) = append_control_event(
                transaction,
                ControlEvent {
                    event_id: stored,
                    invocation_id: "platform/stored-run-kind".into(),
                    event_type,
                    producer: "platform",
                    occurred_at: Utc::now(),
                    run_id: None,
                    payload: json!({"platform": platform}),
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
            let read = delivered
                .iter()
                .find(|event| event.event_id == stored)
                .map(|event| serde_json::to_value(&event.payload.platform).expect("event"))
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the stored event is delivered: {delivered:?}",
                        test_case.description
                    )
                });
            assert_eq!(
                read[test_case.expected_field.0], test_case.expected_field.1,
                "{}: it reads with the new spelling",
                test_case.description
            );
            http_stop.send(()).expect("stop receiver");
            server.await.expect("server task").expect("server stopped");
            close_test_store(fixture).await;
        });
    }
}
