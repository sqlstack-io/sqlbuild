//! Independent check health survives non-decisive outcomes, other scopes and cursor replay.

use crate::declarations::models::TriggerRecord;
use std::cell::Cell;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::sensors::tests::helpers::{DRAIN_TICKS, drain_sensor};
use crate::sensors::tests::helpers::{change, finish_run, snapshot};
use crate::sensors::tests::test_types::SensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::read_recall_events;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_store::store::testing::STATEMENTS;

/// Store statements one trigger's drain issues at most, measured at 1,699 and 1,675 on SQLite and PostgreSQL alike; one more statement per tick makes at least 1,835.
const DRAIN_STATEMENTS_AT_MOST: usize = 1_800;
/// Only stops a drain that never ends; the statement count, not this, bounds the work.
const HANG_GUARD_SECONDS: u64 = 600;

#[test]
fn given_independent_check_failures_when_nondecisive_results_arrive_then_only_executed_success_recovers()
 {
    let test_cases = [
        SensorTestCase {
            description: "SQLite check transitions",
            backend: Backend::Sqlite,
            expected_runs: 5,
        },
        SensorTestCase {
            description: "PostgreSQL check transitions",
            backend: Backend::Postgres,
            expected_runs: 5,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required store");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            migrate_store(store).await.expect("warm migration");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let other = create_location(store, "products", "test-admin")
                .await
                .expect("other location");
            let mut input = snapshot(location);
            input.nodes.get_mut("orders").expect("orders check").kind = "check".into();
            input
                .nodes
                .get_mut("customers")
                .expect("customers check")
                .kind = "check".into();
            input.documents.insert("jobs".into(), json!({
                "orders": {"description": "Source checks", "selection": ["orders", "customers"]},
                "inventory": {"description": "React to a transition", "selection": ["inventory"]}
            }));
            input.documents.insert("triggers".into(), json!({
                "failed_checks": {"description": "Actual failures", "function": "start_inventory", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "node_event", "selection": ["orders", "customers"], "kinds": ["failed"]}, "minimum_interval_seconds": 1},
                "recovered_checks": {"description": "Actual recoveries", "function": "start_inventory", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "node_event", "selection": ["orders", "customers"], "kinds": ["recovered"]}, "minimum_interval_seconds": 1}
            }));
            publish_snapshot(store, &input).await.expect("publish");
            for scope in [(other, "development"), (location, "staging")] {
                let mut isolated = input.clone();
                isolated.location_id = scope.0;
                isolated.target = scope.1.into();
                publish_snapshot(store, &isolated)
                    .await
                    .expect("isolated snapshot");
            }
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/check_transitions.json");
            let transitions: Vec<serde_json::Value> = serde_json::from_str(
                &std::fs::read_to_string(fixture_path).expect("DuckShop fixture"),
            )
            .expect("DuckShop independent check lifecycle");
            for transition in transitions {
                finish_run(
                    store,
                    &lease,
                    (location, "development"),
                    "orders",
                    serde_json::from_value(transition["outcome"].clone()).expect("run outcome"),
                    serde_json::from_value(transition["nodes"].clone()).expect("check outcomes"),
                    serde_json::from_value(transition["started"].clone()).expect("actual starts"),
                )
                .await;
                // Another location/target cannot clear either check's actual failure.
                for scope in [(other, "development"), (location, "staging")] {
                    finish_run(
                        store,
                        &lease,
                        scope,
                        "orders",
                        RunOutcome::Success,
                        [NodeOutcome::Success; 2],
                        [true; 2],
                    )
                    .await;
                }
            }
            let history = read_recall_events(store, 0, 1000).await.expect("history");
            assert_eq!(
                history
                    .iter()
                    .filter(|event| event["event_type"] == "run_node_finished"
                        && event["payload"]["change"]["change"]["outcome"] == "cancelled")
                    .count(),
                1
            );
            let triggers = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers");
            let mut queued = 0;
            for trigger in &triggers {
                let (count, statements) = STATEMENTS
                    .scope(Cell::new(0), async {
                        let count = tokio::time::timeout(
                            Duration::from_secs(HANG_GUARD_SECONDS),
                            drain_sensor(store, &lease, trigger.trigger_id),
                        )
                        .await
                        .unwrap_or_else(|_| {
                            panic!("hang guard: the ticks of {} never finished", trigger.name)
                        });
                        (count, STATEMENTS.with(Cell::get))
                    })
                    .await;
                assert!(
                    statements <= DRAIN_STATEMENTS_AT_MOST,
                    "{}: draining {} issued {statements} store statements over {DRAIN_TICKS} ticks",
                    test_case.description,
                    trigger.name
                );
                assert_eq!(
                    count,
                    if trigger.name == "failed_checks" {
                        3
                    } else {
                        2
                    },
                    "{}",
                    test_case.description
                );
                queued += count;
                change(store, trigger.trigger_id, TriggerChange::ResetCursor).await;
            }
            assert_eq!(queued, test_case.expected_runs);
            tokio::time::sleep(Duration::from_secs(1)).await;
            for trigger in triggers {
                assert_eq!(
                    drain_sensor(store, &lease, trigger.trigger_id).await,
                    if trigger.name == "failed_checks" {
                        3
                    } else {
                        2
                    },
                    "a reset replays each event to a run its key already queued"
                );
            }
            assert_eq!(
                list_runs(store, (location, "development"), 1000)
                    .await
                    .expect("replayed runs")
                    .runs
                    .iter()
                    .filter(|run| run.job_key.as_deref() == Some("inventory"))
                    .count(),
                test_case.expected_runs
            );
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}
