//! A run that started `orders` and ended one of the ways a run ends, and the takeovers later runs see.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::types::RunChangeKind;
use std::collections::BTreeSet;

use chrono::{DateTime, Duration, Utc};
use dagnet_server::sandbox_workers::constants::UNREPORTED_END_KEYS;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::runs::models::{RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::claim_helpers::{node_finished, report};
use crate::runs::tests::helpers::{request, snapshot};
use crate::runs::tests::monitor_helpers::start_run;
use crate::runs::tests::test_types::LostRunEnding;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::constants::DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS;
use dagnet_server::runs::constants::{WAREHOUSE_DEADLINE_KEY, WAREHOUSE_USER_KEY};
use dagnet_server::runs::main::execution::change_run_batch::change_run_batch;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::Takeover;
use dagnet_server::runs::models::{NodeOutcome, RunReasonCode};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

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
    change_run_batch::<SqlRunHost>(
        store,
        (
            RunAuthority::RunProcess {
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
        change_run_batch::<SqlRunHost>(store, (RunAuthority::Scheduler(lease), &[request]), None)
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
        help: None,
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
        reason_code: Some(RunReasonCode::RunProcessLost),
        exit_code: Some(137),
        help: None,
    };
    (
        Vec::new(),
        vec![("worker-lost", lost), (UNREPORTED_END_KEYS[0], failed)],
    )
}

/// Its worker vanished while `orders` ran its cancel callbacks; the scheduler failed it as lost and ended the run.
pub(crate) fn lost_while_stopping(
    claim: &RunClaim,
) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>) {
    let stopping = RunChange::NodeStopping {
        node_key: "orders".into(),
        grace_seconds: 60,
    };
    (vec![stopping], lost_worker(claim).1)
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

/// The takeover of `orders` from `lost`, by `owner`'s warehouse user and untagged statements, clearing the default `stale_claim_timeout` after `lost` ended; none without an owner.
pub(crate) async fn expected(
    store: &ControlStore,
    lost: &RunClaim,
    owner: Option<(&str, u32)>,
) -> Vec<Takeover> {
    let Some((user, untagged)) = owner else {
        return Vec::new();
    };
    vec![Takeover {
        run_id: lost.request.run_id,
        node_keys: BTreeSet::from(["orders".to_owned()]),
        warehouse_user: Some(user.to_owned()),
        untagged_statements: untagged,
        clears_at: ended_at(store, lost.request.run_id).await
            + Duration::seconds(DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS),
    }]
}

/// When the scheduler ended `run`.
pub(crate) async fn ended_at(store: &ControlStore, run: Uuid) -> DateTime<Utc> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Read).await.expect("begin"),
        "SELECT ended_at FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run)],
    )
    .await
    .expect("ended_at");
    commit(transaction).await.expect("commit");
    serde_json::from_value(rows[0]["ended_at"].clone()).expect("ended")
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
                help: None,
            },
        ] {
            report(store, &rebuild, change).await;
        }
    }
}

/// A run that fails `orders` with `R015`, as a worker does when the lost run that started it can't be confirmed stopped, and ends.
pub(crate) async fn failed_for_lost_run(
    store: &ControlStore,
    (lease, scope): (&SchedulerLease, (Uuid, Uuid)),
) -> RunClaim {
    let blocked = start_run(store, lease, &request(scope, 4, 0, &["orders"])).await;
    let failed = RunChange::NodeFinished {
        node_key: "orders".into(),
        outcome: NodeOutcome::Failed,
        rows_affected: None,
        table_rows: None,
        no_change_reason: None,
        error_code: Some("R015".into()),
        skipped_because_of: None,
        error_message: Some("orders wasn't written: run 1 may still write it".into()),
        phase: None,
        action: None,
        warnings: Vec::new(),
        soft_skip: false,
    };
    for change in [
        failed,
        RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason: "orders wasn't written".into(),
            reason_code: Some(RunReasonCode::RunRefused),
            exit_code: Some(1),
            help: None,
        },
    ] {
        report(store, &blocked, change).await;
    }
    blocked
}

/// The run's worker reports that its warehouse stops every statement it sends at `at`; with no `at`, it reports nothing.
pub(crate) async fn warehouse_deadline(
    store: &ControlStore,
    claim: &RunClaim,
    at: Option<DateTime<Utc>>,
) {
    let reported: Vec<RunChangeRequest> = at
        .map(|at| RunChangeRequest {
            event_id: Uuid::new_v5(&claim.claim_id, WAREHOUSE_DEADLINE_KEY.as_bytes()),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change: RunChange::WarehouseDeadline { at },
        })
        .into_iter()
        .collect();
    change_run_batch::<SqlRunHost>(
        store,
        (
            RunAuthority::RunProcess {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            },
            &reported,
        ),
        None,
    )
    .await
    .expect("warehouse deadline");
}

/// The roles fixture's location with the takeover snapshot published, its support person viewing only, and the scheduler lease.
pub(crate) async fn role_setup(
    store: &ControlStore,
) -> (
    SchedulerLease,
    (Uuid, Uuid),
    crate::authorization::tests::test_types::RoleFixture,
) {
    use crate::authorization::tests::role_helpers::{SUPPORT_ROLE, role_fixture};

    migrate_store(store).await.expect("migrate");
    let roles = role_fixture(store).await;
    let mut input = snapshot(roles.location_id);
    input.generation = 2;
    input.documents.insert(
        "roles".into(),
        serde_json::json!({SUPPORT_ROLE: {
            "description": "Answer order questions",
            "grants": crate::runs::tests::retry_helpers::view_only(),
        }}),
    );
    let published = publish_snapshot(store, &input).await.expect("snapshot");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    (lease, (roles.location_id, published.snapshot_id), roles)
}

/// Who confirmed `run`'s statements stopped, from where, and the nodes it cleared, read from the run's events; none when nobody did.
pub(crate) async fn confirmation(
    store: &ControlStore,
    run: Uuid,
) -> Option<(
    String,
    dagnet_server::lost_runs::models::ConfirmedFrom,
    BTreeSet<String>,
)> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Read).await.expect("begin"),
        "SELECT payload FROM recall_events WHERE invocation_id=$1 AND event_type=$2",
        vec![
            Parameter::Text(format!("scheduler/{run}")),
            Parameter::Text("run_statements_confirmed_stopped".into()),
        ],
    )
    .await
    .expect("confirmation");
    commit(transaction).await.expect("commit");
    let stored: serde_json::Value = rows.first()?["payload"].clone();
    let payload: serde_json::Value = stored
        .as_str()
        .map(|text| serde_json::from_str(text).expect("payload"))
        .unwrap_or(stored);
    let Some(RunChange::StatementsConfirmedStopped {
        actor,
        from,
        node_keys,
        ..
    }) = RunChange::stored(&payload).expect("stored")
    else {
        return None;
    };
    Some((actor, from, node_keys))
}

/// The roles fixture's administrator.
pub(crate) fn administrator(roles: &crate::authorization::tests::test_types::RoleFixture) -> Uuid {
    crate::authorization::tests::role_helpers::credentials(&roles.administrator)
}

/// The roles fixture's person who may only view.
pub(crate) fn viewer(roles: &crate::authorization::tests::test_types::RoleFixture) -> Uuid {
    roles.member_id
}
