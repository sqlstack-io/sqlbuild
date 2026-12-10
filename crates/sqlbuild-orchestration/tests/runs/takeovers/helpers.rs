//! A run that started `orders` and ended one of the ways a run ends, and the takeovers later runs see.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::constants::{UNREPORTED_END_KEYS, WAREHOUSE_USER_KEY};
use crate::runs::main::execution::change_run_batch::change_run_batch;
use crate::runs::models::{
    NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunClaim, RunOutcome, RunReasonCode,
    Takeover,
};
use crate::runs::tests::claim_helpers::{node_finished, report};
use crate::runs::tests::helpers::{request, snapshot};
use crate::runs::tests::monitor_helpers::start_run;
use crate::runs::tests::test_types::LostRunEnding;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::ControlStore;

/// A migrated store with a published snapshot, the scheduler lease, and the location and snapshot.
pub(crate) async fn setup(store: &ControlStore) -> (SchedulerLease, (Uuid, Uuid)) {
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("snapshot");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    (lease, (location, published.snapshot_id))
}

/// The run's worker connects as `ETL`, sends two statements untagged and starts `orders`.
pub(crate) async fn started_orders(store: &ControlStore, claim: &RunClaim) {
    let worker = |key: &str, change: RunChange| RunChangeRequest {
        event_id: Uuid::new_v5(&claim.claim_id, key.as_bytes()),
        run_id: claim.request.run_id,
        claim_id: Some(claim.claim_id),
        change,
    };
    change_run_batch(
        store,
        (
            RunAuthority::Worker {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            },
            &[
                worker(
                    WAREHOUSE_USER_KEY,
                    RunChange::WarehouseUser { user: "ETL".into() },
                ),
                worker(
                    "untagged-statements/1",
                    RunChange::UntaggedStatements { count: 1 },
                ),
                worker(
                    "untagged-statements/2",
                    RunChange::UntaggedStatements { count: 2 },
                ),
                worker(
                    "node-started/orders",
                    RunChange::NodeStarted {
                        node_key: "orders".into(),
                    },
                ),
            ],
        ),
        None,
    )
    .await
    .expect("worker facts");
}

/// End the run as `ending` does, while `orders` is still running.
pub(crate) async fn end(
    store: &ControlStore,
    (lease, claim): (&SchedulerLease, &RunClaim),
    ending: LostRunEnding,
) {
    let (reported, recorded) = ending(claim);
    for change in reported {
        report(store, claim, change).await;
    }
    for (key, change) in recorded {
        let request = RunChangeRequest {
            event_id: Uuid::new_v5(&claim.claim_id, key.as_bytes()),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change,
        };
        change_run_batch(store, (RunAuthority::Scheduler(lease), &[request]), None)
            .await
            .expect("scheduler ends the run");
    }
}

fn cancelled() -> RunChange {
    RunChange::Finished {
        outcome: RunOutcome::Cancelled,
        reason: "cancelled".into(),
        reason_code: Some(RunReasonCode::Cancelled),
        exit_code: None,
    }
}

/// Its worker vanished; the scheduler failed its running nodes as lost and ended it.
pub(crate) fn lost_worker(claim: &RunClaim) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>) {
    let lost = RunChange::WorkerLost {
        worker_id: claim.claim_id,
        last_heartbeat_at: None,
        exit_code: Some(137),
    };
    let failed = RunChange::Finished {
        outcome: RunOutcome::Failed,
        reason: "worker lost".into(),
        reason_code: Some(RunReasonCode::WorkerLost),
        exit_code: Some(137),
    };
    (
        Vec::new(),
        vec![("worker-lost", lost), (UNREPORTED_END_KEYS[0], failed)],
    )
}

/// Its cancelled worker was killed for not stopping; the scheduler ended it cancelled.
pub(crate) fn killed_after_cancel(
    _: &RunClaim,
) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>) {
    (Vec::new(), vec![(UNREPORTED_END_KEYS[0], cancelled())])
}

/// Its cancelled worker reported `orders` cancelled while it may still have been running, then was killed.
pub(crate) fn abandoned_then_killed(
    _: &RunClaim,
) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>) {
    let abandoned = node_finished("orders", NodeOutcome::Cancelled);
    (vec![abandoned], vec![(UNREPORTED_END_KEYS[1], cancelled())])
}

/// Its worker stopped its statements and reported the run cancelled itself.
pub(crate) fn worker_cancelled(_: &RunClaim) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>) {
    (vec![cancelled()], Vec::new())
}

/// The takeover of `orders` from `lost`, by `owner`'s warehouse user and untagged statements; none without an owner.
pub(crate) fn expected(lost: &RunClaim, owner: Option<(&str, u32)>) -> Vec<Takeover> {
    owner
        .map(|(user, untagged)| Takeover {
            run_id: lost.request.run_id,
            node_keys: BTreeSet::from(["orders".to_owned()]),
            warehouse_user: Some(user.to_owned()),
            untagged_statements: untagged,
        })
        .into_iter()
        .collect()
}

/// Another run builds each of `rebuilt` cleanly, after the first run ended.
pub(crate) async fn rebuild(
    store: &ControlStore,
    (lease, scope): (&SchedulerLease, (Uuid, Uuid)),
    rebuilt: &[&str],
) {
    for node in rebuilt {
        let rebuild = start_run(store, lease, &request(scope, 2, 0, &[node])).await;
        for change in [
            RunChange::NodeStarted {
                node_key: (*node).into(),
            },
            node_finished(node, NodeOutcome::Success),
            RunChange::Finished {
                outcome: RunOutcome::Success,
                reason: String::new(),
                reason_code: None,
                exit_code: Some(0),
            },
        ] {
            report(store, &rebuild, change).await;
        }
    }
}
