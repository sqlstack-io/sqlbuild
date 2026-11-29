//! A run is admitted with the nodes that are free and waits for each held one; a node the run gives up passes at once to the run that waited longest.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::execution::heartbeat_run::heartbeat_run;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{NodeOutcome, RunChange, RunOrigin, RunOutcome, RunStatus};
use crate::runs::tests::claim_helpers::{holders, keys, node_finished, owned, report};
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::runs::tests::test_types::MidRunRerunTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_node_failing_mid_run_when_a_rerun_of_it_and_its_blocked_descendant_arrives_then_it_builds_while_the_active_run_keeps_building()
 {
    let test_cases = [
        MidRunRerunTestCase {
            description: "SQLite rerun takes the failed node and its blocked descendant mid-run",
            backend: Backend::Sqlite,
            expected_waiting: &["orders", "products"],
            expected_handed_over: &[("customers", 1), ("orders", 2), ("products", 2)],
            expected_statuses: &[(1, RunStatus::Running), (2, RunStatus::Success)],
            expected_still_held: &[("customers", 1)],
        },
        MidRunRerunTestCase {
            description: "PostgreSQL rerun takes the failed node and its blocked descendant mid-run",
            backend: Backend::Postgres,
            expected_waiting: &["orders", "products"],
            expected_handed_over: &[("customers", 1), ("orders", 2), ("products", 2)],
            expected_statuses: &[(1, RunStatus::Running), (2, RunStatus::Success)],
            expected_still_held: &[("customers", 1)],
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let scope = (location, published.snapshot_id);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let mut active = request(scope, 1, 0, &["customers", "orders", "products"]);
            active.job_key = Some("nightly_job".into());
            queue(store, &active).await;
            let active = claim_next_run(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("the active run starts");
            report(store, &active, RunChange::Started).await;
            report(
                store,
                &active,
                RunChange::NodeStarted {
                    node_key: "customers".into(),
                },
            )
            .await;
            report(store, &active, node_finished("orders", NodeOutcome::Failed)).await;

            let mut rerun = request(scope, 2, 0, &["orders", "products"]);
            rerun.job_key = Some("nightly_job".into());
            rerun.origin = RunOrigin::Rerun;
            rerun.rerun_of_run_id = Some(active.request.run_id);
            queue(store, &rerun).await;
            let rerun = claim_next_run(store, &lease, &limits, None)
                .await
                .expect("claim")
                .expect("a rerun starts while its job's run is still running");
            assert_eq!(
                heartbeat_run(store, (rerun.request.run_id, rerun.claim_id))
                    .await
                    .expect("heartbeat")
                    .waiting_nodes,
                keys(test_case.expected_waiting),
                "{}: the rerun waits while the active run holds the failed node and its blocked descendant",
                test_case.description
            );

            report(
                store,
                &active,
                RunChange::ClaimsReleased {
                    node_keys: keys(test_case.expected_waiting),
                },
            )
            .await;
            assert!(
                heartbeat_run(store, (rerun.request.run_id, rerun.claim_id))
                    .await
                    .expect("heartbeat")
                    .waiting_nodes
                    .is_empty(),
                "{}: the released nodes pass to the rerun at once",
                test_case.description
            );
            assert_eq!(
                holders(store).await,
                owned(test_case.expected_handed_over),
                "{}",
                test_case.description
            );

            report(store, &rerun, RunChange::Started).await;
            for node in test_case.expected_waiting {
                report(store, &rerun, node_finished(node, NodeOutcome::Success)).await;
            }
            report(
                store,
                &rerun,
                RunChange::Finished {
                    outcome: RunOutcome::Success,
                    reason: "rebuilt".into(),
                    exit_code: Some(0),
                },
            )
            .await;
            let statuses: BTreeMap<u128, RunStatus> =
                list_runs(store, (location, "development"), 10)
                    .await
                    .expect("runs")
                    .into_iter()
                    .map(|run| (run.run_id.as_u128(), run.status))
                    .collect();
            assert_eq!(
                statuses,
                test_case.expected_statuses.iter().copied().collect(),
                "{}: the rerun finished while the active run keeps building",
                test_case.description
            );
            assert_eq!(
                holders(store).await,
                owned(test_case.expected_still_held),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
