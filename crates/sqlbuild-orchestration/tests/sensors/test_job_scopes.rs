//! A job's run narrowed at launch is a partial run, so a sensor on the job's success ignores it.

use crate::declarations::models::TriggerRecord;
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::sensors::tests::helpers::{evaluate_sensors, finish_narrowed_run, finish_run, snapshot};
use crate::sensors::tests::test_types::JobScopeSensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;

#[test]
fn given_a_sensor_on_a_jobs_success_when_a_run_narrowed_at_launch_and_a_full_run_succeed_then_only_the_full_run_fires_it()
 {
    let test_cases = [
        JobScopeSensorTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_fired: [0, 1],
        },
        JobScopeSensorTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_fired: [0, 1],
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
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({
                    "orders": {"description": "Refresh orders", "selection": ["orders", "customers"]},
                    "inventory": {"description": "Refresh inventory", "selection": ["orders"]}
                }),
            );
            input.documents.insert(
                "triggers".into(),
                json!({"orders_success": {
                    "description": "Report when orders succeed", "function": "start_inventory",
                    "code_hash": "v1", "timeout_seconds": 60, "minimum_interval_seconds": 1,
                    "when": {"kind": "run_event", "job_key": "orders", "kinds": ["success"]}
                }}),
            );
            publish_snapshot(store, &input)
                .await
                .expect("publish sensors");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let triggers = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers");
            let mut fired: BTreeMap<String, usize> = BTreeMap::new();
            let evaluate = async |fired: &mut BTreeMap<String, usize>| {
                tokio::time::sleep(Duration::from_millis(1100)).await;
                for (name, count) in evaluate_sensors(store, &lease, &triggers).await {
                    *fired.entry(name).or_default() += count;
                }
                fired.get("orders_success").copied().unwrap_or_default()
            };
            finish_narrowed_run(
                store,
                &lease,
                (location, "development"),
                "orders",
                &["orders"],
            )
            .await;
            let after_narrowed = evaluate(&mut fired).await;
            finish_run(
                store,
                &lease,
                (location, "development"),
                "orders",
                RunOutcome::Success,
                [NodeOutcome::Success; 2],
                [true; 2],
            )
            .await;
            let after_full = evaluate(&mut fired).await;
            assert_eq!(
                [after_narrowed, after_full],
                test_case.expected_fired,
                "{}: a run of the job narrowed at launch is partial and doesn't fire the sensor; a full run does",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
