//! A run is admitted with the nodes that are free and waits for each held one; a node the run gives up passes at once to the run that waited longest.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::execution::heartbeat_run::heartbeat_run;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{
    NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunClaim, RunOrigin, RunOutcome,
    RunStatus,
};
use crate::runs::tests::claim_helpers::holders;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::ControlStore;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

/// The claimed run's worker reports `change`.
async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    change_run(
        store,
        RunAuthority::Worker {
            run_id: claim.request.run_id,
            claim_id: claim.claim_id,
        },
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change,
        },
    )
    .await
    .expect("worker fact");
}

fn node_finished(node_key: &str, outcome: NodeOutcome) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
        rows_affected: None,
        table_rows: None,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: None,
        error_message: None,
        phase: None,
    }
}

fn keys(nodes: &[&str]) -> BTreeSet<String> {
    nodes.iter().map(|node| (*node).to_owned()).collect()
}

#[test]
fn given_a_node_failing_mid_run_when_a_rerun_of_it_and_its_blocked_descendant_arrives_then_it_builds_while_the_active_run_keeps_building()
 {
    for backend in [Backend::Sqlite, Backend::Postgres] {
        run(async {
            let Some(fixture) = open_test_store(backend).await else {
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
                keys(&["orders", "products"]),
                "{backend:?}: the rerun waits while the active run holds the failed node and its blocked descendant"
            );

            report(
                store,
                &active,
                RunChange::ClaimsReleased {
                    node_keys: keys(&["orders", "products"]),
                },
            )
            .await;
            assert!(
                heartbeat_run(store, (rerun.request.run_id, rerun.claim_id))
                    .await
                    .expect("heartbeat")
                    .waiting_nodes
                    .is_empty(),
                "{backend:?}: the released nodes pass to the rerun at once"
            );
            assert_eq!(
                holders(store).await,
                BTreeMap::from([
                    ("customers".to_owned(), 1),
                    ("orders".to_owned(), 2),
                    ("products".to_owned(), 2),
                ]),
                "{backend:?}"
            );

            report(store, &rerun, RunChange::Started).await;
            for node in ["orders", "products"] {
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
                BTreeMap::from([(1, RunStatus::Running), (2, RunStatus::Success)]),
                "{backend:?}: the rerun finished while the active run keeps building"
            );
            assert_eq!(
                holders(store).await,
                BTreeMap::from([("customers".to_owned(), 1)]),
                "{backend:?}"
            );
            close_test_store(fixture).await;
        });
    }
}
