//! Unavailable locations cannot monopolize the shared due-sensor page: another location's sensor still gets its tick.

use crate::scheduler::models::ProjectScheduler;
use chrono::{TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::scheduler::tests::test_types::SensorFairnessTestCase;
use crate::sensors::tests::helpers::{append_events, evaluations, snapshot};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_server::sensors::models::SensorEvaluationOutcome;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_pending_custom_sensors_when_scheduling_then_rechecks_wait_and_other_locations_progress() {
    let test_cases = [
        SensorFairnessTestCase {
            description: "SQLite pending callback waits",
            backend: Backend::Sqlite,
            pending: 1,
            builtin_status: "paused",
            expected_reached: 0,
        },
        SensorFairnessTestCase {
            description: "PostgreSQL pending callback waits",
            backend: Backend::Postgres,
            pending: 1,
            builtin_status: "paused",
            expected_reached: 0,
        },
        SensorFairnessTestCase {
            description: "SQLite unavailable callback page permits builtin progress",
            backend: Backend::Sqlite,
            pending: 100,
            builtin_status: "running",
            expected_reached: 1,
        },
        SensorFairnessTestCase {
            description: "PostgreSQL unavailable callback page permits builtin progress",
            backend: Backend::Postgres,
            pending: 100,
            builtin_status: "running",
            expected_reached: 1,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate fairness store");
            let custom = create_location(store, "fulfillment", "test-admin")
                .await
                .expect("callback location");
            let builtin = create_location(store, "reporting", "test-admin")
                .await
                .expect("builtin location");
            let mut input = snapshot(custom);
            input.documents.insert("triggers".into(), json!({}));
            for index in 0..test_case.pending {
                input.documents.get_mut("triggers").expect("triggers")[format!("orders_{index}")] = json!({
                    "description": "Poll fulfillment", "function": "orders_ready", "code_hash": "orders_v1", "timeout_seconds": 60,
                    "minimum_interval_seconds": 1
                });
            }
            publish_snapshot(store, &input)
                .await
                .expect("publish unavailable callbacks");
            publish_snapshot(store, &snapshot(builtin))
                .await
                .expect("publish independent builtin");
            let transaction = begin(store, TransactionMode::Write)
                .await
                .expect("set due order");
            let (transaction, _) = query(transaction,
                "UPDATE sqb_trigger_state SET next_due_at=$1 WHERE trigger_id IN (SELECT trigger_id FROM sqb_triggers WHERE location_id=$2)",
                vec![Parameter::Time(Utc::now() - TimeDelta::hours(2)), Parameter::Id(custom)]).await.expect("callbacks first");
            let (transaction, _) = query(transaction,
                "UPDATE sqb_trigger_state SET next_due_at=$1,status=$2 WHERE trigger_id IN (SELECT trigger_id FROM sqb_triggers WHERE location_id=$3)",
                vec![Parameter::Time(Utc::now() - TimeDelta::hours(1)), Parameter::Text(test_case.builtin_status.into()), Parameter::Id(builtin)]).await.expect("builtin last");
            commit(transaction).await.expect("commit due order");
            append_events(store, 0..1, Utc::now()).await;
            let (state, first) = SchedulerState::scheduler_cycle::<ProjectScheduler>(
                store,
                SchedulerState::new(Uuid::now_v7()),
            )
            .await
            .expect("pending page");
            assert_eq!(
                first.evaluated, test_case.pending,
                "{}",
                test_case.description
            );
            assert_eq!(
                first.wait_for.is_zero(),
                test_case.expected_reached == 1,
                "{}: only genuinely overdue unprocessed work should require an immediate retry",
                test_case.description
            );
            SchedulerState::scheduler_cycle::<ProjectScheduler>(store, state)
                .await
                .expect("next page");
            let facts = evaluations(store).await;
            assert_eq!(
                facts
                    .iter()
                    .filter(|fact| fact.outcome == SensorEvaluationOutcome::Requested)
                    .count(),
                test_case.pending + test_case.expected_reached,
                "{}",
                test_case.description
            );
            assert_eq!(
                facts
                    .iter()
                    .filter(|fact| fact.outcome != SensorEvaluationOutcome::Requested)
                    .count(),
                0,
                "{}: no location answered, so no tick has finished",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
