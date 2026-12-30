//! Real lifecycle facts exercise any-run rebuilds, early delivery and paged atomic recovery.

use crate::declarations::models::TriggerRecord;
use crate::runs::models::SqlRunHost;
use crate::sensors::models::SensorDefinition;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::{
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
};
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::sensors::tests::helpers::{change, finish_run, snapshot};
use crate::sensors::tests::helpers::{complete_starting_job, drain_sensor};
use crate::sensors::tests::test_types::SensorTestCase;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;

#[test]
fn given_any_run_rebuilds_when_consuming_then_only_genuine_scoped_successes_queue_once_per_finish()
{
    let test_cases = [
        SensorTestCase {
            description: "SQLite any-run node successes",
            backend: Backend::Sqlite,
            expected_runs: 8,
        },
        SensorTestCase {
            description: "PostgreSQL any-run node successes",
            backend: Backend::Postgres,
            expected_runs: 8,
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
            input.documents.insert("jobs".into(), json!({
                "orders": {"description": "Source orders", "selection": ["orders", "customers"]},
                "inventory": {"description": "Sensor destination", "selection": ["orders", "customers"]}
            }));
            input.documents.insert("groups".into(), json!({
                "daily_orders": {"description": "Source group", "selection": ["orders", "customers"], "jobs": {"orders": []}}
            }));
            input.documents.insert("triggers".into(), json!({
                "rebuilt_orders": {"description": "Each genuine rebuild", "function": "start_inventory", "code_hash": "v1", "timeout_seconds": 60,
                    "when": {"kind": "node_event", "selection": ["orders", "customers"], "kinds": ["success"]},
                    "minimum_interval_seconds": 1}
            }));
            publish_snapshot(store, &input).await.expect("publish");
            let mut isolated = input.clone();
            isolated.location_id = other;
            publish_snapshot(store, &isolated)
                .await
                .expect("other location snapshot");
            isolated.location_id = location;
            isolated.target = "staging".into();
            publish_snapshot(store, &isolated)
                .await
                .expect("other target snapshot");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let trigger = list_triggers::<TriggerRecord>(store, location, "development")
                .await
                .expect("triggers")
                .remove(0);
            for (outcome, nodes, started) in [
                (RunOutcome::Success, [NodeOutcome::Success; 2], [true; 2]),
                (RunOutcome::Success, [NodeOutcome::Success; 2], [false; 2]),
                (
                    RunOutcome::Warn,
                    [NodeOutcome::Warn, NodeOutcome::Success],
                    [true; 2],
                ),
                (RunOutcome::Failed, [NodeOutcome::Failed; 2], [true; 2]),
                (
                    RunOutcome::Failed,
                    [NodeOutcome::Skipped, NodeOutcome::Success],
                    [false, true],
                ),
                (
                    RunOutcome::Cancelled,
                    [NodeOutcome::Cancelled; 2],
                    [true; 2],
                ),
            ] {
                finish_run(
                    store,
                    &lease,
                    (location, "development"),
                    "orders",
                    outcome,
                    nodes,
                    started,
                )
                .await;
            }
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
            finish_run(
                store,
                &lease,
                (location, "development"),
                "daily_orders",
                RunOutcome::Success,
                [NodeOutcome::Success; 2],
                [true; 2],
            )
            .await;
            for _ in 0..46 {
                finish_run(
                    store,
                    &lease,
                    (location, "development"),
                    "orders",
                    RunOutcome::Success,
                    [NodeOutcome::Success; 2],
                    [false; 2],
                )
                .await;
            }
            let run_id = Uuid::now_v7();
            let context = AuditContext {
                actor: "test-admin".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id,
                    location_id: location,
                    target: "development".into(),
                    job_key: "orders".into(),
                    reason: "Deliver before whole-run completion".into(),
                    priority: 10,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request running source");
            let claim = claim_next_run::<SqlRunHost>(
                store,
                &lease,
                &BTreeMap::new(),
                Some((location, "development")),
            )
            .await
            .expect("claim")
            .expect("ready");
            assert_eq!(claim.request.run_id, run_id);
            let authority = RunAuthority::RunProcess {
                run_id,
                claim_id: claim.claim_id,
            };
            let changes = [
                RunChange::Started,
                RunChange::NodeStarted {
                    node_key: "orders".into(),
                },
                RunChange::NodeFinished {
                    node_key: "orders".into(),
                    outcome: NodeOutcome::Success,
                    rows_affected: None,
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: None,
                    error_message: None,
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                    soft_skip: false,
                },
            ];
            for change in changes {
                let request = RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id,
                    claim_id: Some(claim.claim_id),
                    change,
                };
                let mut wrong = request.clone();
                wrong.claim_id = Some(Uuid::now_v7());
                assert!(
                    change_run::<SqlRunHost>(store, authority, &wrong)
                        .await
                        .is_err(),
                    "another claim cannot supply start/finish evidence"
                );
                assert!(
                    change_run::<SqlRunHost>(store, authority, &request)
                        .await
                        .expect("worker fact")
                );
                assert!(
                    !change_run::<SqlRunHost>(store, authority, &request)
                        .await
                        .expect("duplicate worker fact")
                );
            }
            let pending = begin_sensor_evaluation::<SensorDefinition>(
                store,
                &lease,
                (trigger.trigger_id, None),
            )
            .await
            .expect("request evaluation")
            .expect("due");
            let replica = second_store(store).await;
            let fault = TransactionFault {
                description: "node cursor rollback",
                table: "sqb_trigger_state",
                operation: "UPDATE",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT, 'injected node cursor failure')",
                postgres_body: "RAISE EXCEPTION 'injected node cursor failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                complete_starting_job(store, &lease, &pending)
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert!(
                list_runs(store, (location, "development"), 1000)
                    .await
                    .expect("rollback")
                    .runs
                    .iter()
                    .all(|run| run.job_key.as_deref() != Some("inventory"))
            );
            assert_eq!(
                begin_sensor_evaluation::<SensorDefinition>(
                    &replica,
                    &lease,
                    (trigger.trigger_id, None)
                )
                .await
                .expect("recover pending"),
                Some(pending.clone())
            );
            assert_eq!(
                tokio::time::timeout(
                    Duration::from_secs(5),
                    complete_starting_job(&replica, &lease, &pending),
                )
                .await
                .expect("bounded tick")
                .expect("first event"),
                1
            );
            assert_eq!(
                complete_starting_job(store, &lease, &pending)
                    .await
                    .expect("duplicate completion"),
                0
            );
            assert_eq!(
                drain_sensor(store, &lease, trigger.trigger_id).await,
                6,
                "the other genuine rebuilds each get a tick; unstarted finishes never match"
            );
            for change in [
                RunChange::NodeStarted {
                    node_key: "customers".into(),
                },
                RunChange::NodeFinished {
                    node_key: "customers".into(),
                    outcome: NodeOutcome::Success,
                    rows_affected: None,
                    table_rows: None,
                    no_change_reason: None,
                    error_code: None,
                    skipped_because_of: None,
                    error_message: None,
                    phase: None,
                    action: None,
                    warnings: Vec::new(),
                    soft_skip: false,
                },
            ] {
                change_run::<SqlRunHost>(
                    store,
                    authority,
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id,
                        claim_id: Some(claim.claim_id),
                        change,
                    },
                )
                .await
                .expect("later node in the same run");
            }
            assert_eq!(
                drain_sensor(store, &lease, trigger.trigger_id).await,
                1,
                "distinct successful finishes in the same run must not collapse"
            );
            let runs = list_runs(store, (location, "development"), 1000)
                .await
                .expect("runs")
                .runs;
            assert_eq!(
                runs.iter()
                    .filter(|run| run.job_key.as_deref() == Some("inventory"))
                    .count(),
                test_case.expected_runs,
                "{}",
                test_case.description
            );
            assert_eq!(
                runs.iter()
                    .find(|run| run.run_id == run_id)
                    .expect("source retained")
                    .status,
                dagnet_server::groups::models::RunStatus::Running
            );
            change(store, trigger.trigger_id, TriggerChange::ResetCursor).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            drain_sensor(store, &lease, trigger.trigger_id).await;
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
            close_store(replica).await;
            close_test_store(fixture).await;
        });
    }
}
