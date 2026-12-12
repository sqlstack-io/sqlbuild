//! The store statements and the longest writer-lock hold of each scheduler step and heavy write on a job group, whatever its size.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::helpers::begun;
use crate::credentials::tests::role_helpers::{credentials, role_fixture};
use crate::runs::constants::RUN_CHANGES_PER_TURN;
use crate::runs::main::execution::advance_groups::advance_groups;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::change_run_batch::change_run_batch;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::main::requests::request_member_cancel::request_member_cancel;
use crate::runs::main::requests::request_member_retry::request_member_retry;
use crate::runs::models::{
    CancelMemberRequest, JobRunRequest, NodeLogLevel, NodeOutcome, RetryMemberRequest,
    RetryMemberScope, RunAuthority, RunChange, RunChangeRequest, RunClaim, RunOutcome,
};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::{BatchTurnCost, Started, StepCost};
use crate::scheduler::main::renew_lease::renew_lease;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::models::SnapshotInput;
use crate::store::_helpers::statement_count::{DECODED, LONGEST_HOLD, STATEMENTS};
use crate::store::main::{
    begin::begin, commit::commit, migrate_store::migrate_store, query::query,
};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::store::tests::clock_helpers::with_database_clock;
use crate::store::tests::store_helpers::{close_test_store, open_test_store};
use crate::store::tests::store_test_types::Backend;

/// The group's job key.
const WIDE_GROUP: &str = "wide_job_group";

/// The group's snapshot: `seed_job` builds `seed`, then `wide_job` builds `width` nodes reading it and is skipped when the seed fails.
fn wide_group_snapshot(location: Uuid, width: usize) -> SnapshotInput {
    let mut input = snapshot(location);
    // The role fixture published the location's first generation.
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    input.nodes.insert("seed".into(), model.clone());
    let wide: Vec<String> = (0..width).map(|index| format!("wide_{index:04}")).collect();
    for key in &wide {
        let mut node = model.clone();
        node.definition["deps"] = json!(["seed"]);
        input.nodes.insert(key.clone(), node);
    }
    let mut selection = wide.clone();
    selection.push("seed".into());
    input.documents.insert(
        "jobs".into(),
        json!({
            "seed_job": {"description": "Load the seed", "selection": ["seed"]},
            "wide_job": {"description": "Build every product", "selection": wide}
        }),
    );
    input.documents.insert(
        "groups".into(),
        json!({WIDE_GROUP: {
            "description": "Seed, then every product",
            "selection": selection,
            "jobs": {"seed_job": [], "wide_job": ["seed_job"]},
            "dependency_failure": {"wide_job": "skip"}
        }}),
    );
    input
}

/// `step`'s store statements, its decoded node definitions and the longest any of its writers held the lock. The step is boxed, so an unoptimised build keeps it off the test thread's stack.
async fn measured<T>(step: impl Future<Output = T>) -> (T, StepCost) {
    let counted = async {
        let value = Box::pin(step).await;
        let cost = StepCost {
            statements: STATEMENTS.with(Cell::get),
            decoded: DECODED.with(Cell::get),
            hold: LONGEST_HOLD.with(Cell::get),
        };
        (value, cost)
    };
    STATEMENTS
        .scope(
            Cell::new(0),
            DECODED.scope(
                Cell::new(0),
                LONGEST_HOLD.scope(Cell::new(Duration::ZERO), counted),
            ),
        )
        .await
}

/// Publish the group with `width` wide nodes for a fresh location, plan it, and request its run, measured as `request a group run`, then admit it, measured as `admit the group`.
async fn start(
    store: &ControlStore,
    width: usize,
    costs: &mut BTreeMap<&'static str, StepCost>,
) -> Started {
    let roles = role_fixture(store).await;
    let published = publish_snapshot(store, &wide_group_snapshot(roles.location_id, width))
        .await
        .expect("publish");
    let group = Uuid::now_v7();
    let request = JobRunRequest {
        run_id: group,
        location_id: roles.location_id,
        target: "development".into(),
        job_key: WIDE_GROUP.into(),
        reason: "Build every product".into(),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    };
    // Run follows a plan, and planning decodes the snapshot every reader then shares; decoded just before Run,
    // so tests decoding other snapshots alongside are unlikely to have evicted it from the two-snapshot cache.
    snapshot_nodes(store, published.snapshot_id)
        .await
        .expect("decode");
    let (requested, cost) =
        measured(request_job_run(store, (&roles.context, None), &request)).await;
    requested.expect("request group");
    costs.insert("request a group run", cost);
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let started = Started {
        location: roles.location_id,
        group,
        lease,
        person: (roles.context, credentials(&roles.administrator)),
    };
    let ((), cost) = measured(advance(store, &started)).await;
    costs.insert("admit the group", cost);
    started
}

/// The scheduler renews its lease, outside any measured step, so a slow 5,000-node scenario keeps it.
async fn renew(store: &ControlStore, started: &Started) {
    renew_lease(store, &started.lease).await.expect("renew");
}

/// One scheduler pass over the location's groups.
async fn advance(store: &ControlStore, started: &Started) {
    advance_groups(
        store,
        &started.lease,
        (&BTreeMap::new(), (started.location, "development")),
    )
    .await
    .expect("advance groups");
}

/// The next member a worker claims.
async fn claim(store: &ControlStore, started: &Started) -> RunClaim {
    claim_next_run(store, &started.lease, &BTreeMap::new(), None)
        .await
        .expect("claim")
        .expect("a member is claimable")
}

/// The worker running `claim` reports `change`.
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

/// The wide member runs every node to `status` at once, so a wide member costs no more to set up than a narrow one, then ends as `outcome`.
async fn run_wide(store: &ControlStore, started: &Started, (status, outcome): (&str, RunOutcome)) {
    renew(store, started).await;
    advance(store, started).await;
    renew(store, started).await;
    let wide = claim(store, started).await;
    report(store, &wide, RunChange::Started).await;
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_run_nodes SET status=$2, rows_affected=1 WHERE run_id=$1 AND kind='node'",
        vec![
            Parameter::Id(wide.request.run_id),
            Parameter::Text(status.into()),
        ],
    )
    .await
    .expect("every wide node ends");
    commit(transaction).await.expect("commit");
    report(
        store,
        &wide,
        RunChange::Finished {
            outcome,
            reason: "synthetic member ended".into(),
            reason_code: None,
            exit_code: Some(1),
        },
    )
    .await;
}

/// While the seed runs, a person cancels the queued wide member, then the group: `cancel a queued member` and `cancel the group`.
async fn cancelling(
    store: &ControlStore,
    width: usize,
    costs: &mut BTreeMap<&'static str, StepCost>,
) {
    let started = start(store, width, costs).await;
    renew(store, &started).await;
    let _seed = claim(store, &started).await;
    let (context, person) = &started.person;
    let cancel = CancelMemberRequest {
        event_id: Uuid::now_v7(),
        job_group_run_id: started.group,
        job_key: "wide_job".into(),
        reason: "The products feed is late".into(),
        force: false,
    };
    let (cancelled, cost) =
        measured(request_member_cancel(store, (context, *person), &cancel)).await;
    cancelled.expect("cancel the wide member");
    costs.insert("cancel a queued member", cost);
    renew(store, &started).await;
    let ((), cost) = measured(async {
        change_run(
            store,
            RunAuthority::Operator(context),
            &RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: started.group,
                claim_id: None,
                change: RunChange::CancelRequested {
                    actor: context.actor.clone(),
                    reason: "Cancel the products".into(),
                },
            },
        )
        .await
        .expect("cancel group");
        advance(store, &started).await;
    })
    .await;
    costs.insert("cancel the group", cost);
}

/// The wide member fails on every node, then a person retries it and the scheduler passes over the group while the retry waits for a worker: `retry a member` and `advance a group with a queued member retry`.
async fn retrying(
    store: &ControlStore,
    width: usize,
    costs: &mut BTreeMap<&'static str, StepCost>,
) {
    let started = start(store, width, costs).await;
    renew(store, &started).await;
    let seed = claim(store, &started).await;
    finish(store, &seed, (NodeOutcome::Success, RunOutcome::Success)).await;
    run_wide(store, &started, ("failed", RunOutcome::Failed)).await;
    let (context, person) = &started.person;
    let retry = RetryMemberRequest {
        run_id: Uuid::now_v7(),
        job_group_run_id: started.group,
        job_key: "wide_job".into(),
        scope: RetryMemberScope::UnfinishedNodes,
        reason: "Retried from the web UI".into(),
    };
    let (retried, cost) = measured(request_member_retry(store, (context, *person), &retry)).await;
    retried.expect("retry the wide member");
    costs.insert("retry a member", cost);
    renew(store, &started).await;
    let ((), cost) = measured(advance(store, &started)).await;
    costs.insert("advance a group with a queued member retry", cost);
}

/// A migrated store of `backend`.
async fn fresh(backend: Backend) -> crate::store::tests::store_test_types::TestStore {
    let fixture = open_test_store(backend).await.expect("required backend");
    migrate_store(&fixture.store).await.expect("migrate");
    fixture
}

/// Each step's cost on a fresh `backend` store per scenario, for a wide member of `width` nodes. Each scenario's future is boxed: an unoptimised build holds the whole chain of steps inline, which overflows a test thread's stack.
pub(crate) async fn step_costs(backend: Backend, width: usize) -> BTreeMap<&'static str, StepCost> {
    let mut costs: BTreeMap<&'static str, StepCost> = BTreeMap::new();
    let fixture = fresh(backend).await;
    Box::pin(cancelling(&fixture.store, width, &mut costs)).await;
    close_test_store(fixture).await;
    let fixture = fresh(backend).await;
    Box::pin(retrying(&fixture.store, width, &mut costs)).await;
    close_test_store(fixture).await;
    costs
}

/// How many of `run`'s nodes are stored as their worker built them, as the per-change path stores them: ended successfully after starting, with their rows, their progress, their finish as the last change and their log line.
async fn built_nodes(store: &ControlStore, run: Uuid) -> usize {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS ended FROM sqb_run_nodes n WHERE n.run_id=$1 AND n.kind='node' AND n.status='success' \
         AND n.ended_at > n.started_at AND n.rows_affected=1 AND n.rows_so_far=1 \
         AND n.finished_storage_id = n.changed_storage_id \
         AND EXISTS (SELECT 1 FROM sqb_run_node_logs l WHERE l.run_id=n.run_id AND l.node_key=n.node_key)",
        vec![Parameter::Id(run)],
    )
    .await
    .expect("count nodes");
    commit(transaction).await.expect("commit");
    rows[0]["ended"]
        .as_i64()
        .and_then(|ended| usize::try_from(ended).ok())
        .expect("a count")
}

/// The worker running `wide` reports the nodes `from..from + count` as a real worker does: each starts, logs a line, reports its rows so far and finishes.
fn node_results(wide: &RunClaim, (from, count): (usize, usize)) -> Vec<RunChangeRequest> {
    let request = |change: RunChange| RunChangeRequest {
        event_id: Uuid::now_v7(),
        run_id: wide.request.run_id,
        claim_id: Some(wide.claim_id),
        change,
    };
    (from..from + count)
        .flat_map(|index| {
            let node_key = format!("wide_{index:04}");
            [
                RunChange::NodeStarted {
                    node_key: node_key.clone(),
                },
                RunChange::NodeLog {
                    node_key: node_key.clone(),
                    level: NodeLogLevel::Info,
                    message: format!("built {node_key}"),
                },
                RunChange::NodeProgress {
                    node_key: node_key.clone(),
                    rows_so_far: 1,
                },
                RunChange::NodeFinished {
                    node_key,
                    outcome: NodeOutcome::Success,
                    rows_affected: Some(1),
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
            ]
        })
        .map(request)
        .collect()
}

/// The worker running `wide` reports `count` node results after the first `from`, in one batch, measured; then sends the same batch again.
async fn report_batch(
    store: &ControlStore,
    wide: &RunClaim,
    (from, count): (usize, usize),
) -> BatchTurnCost {
    let authority = RunAuthority::Worker {
        run_id: wide.request.run_id,
        claim_id: wide.claim_id,
    };
    let changes = node_results(wide, (from, count));
    let ((applied, turns), cost) =
        measured(begun(change_run_batch(store, (authority, &changes), None))).await;
    assert!(
        applied.expect("batch").iter().all(|new| *new),
        "a first batch is new"
    );
    let writes = turns
        .iter()
        .filter(|mode| matches!(mode, TransactionMode::Write))
        .count();
    let again = change_run_batch(store, (authority, &changes), None)
        .await
        .expect("batch again");
    BatchTurnCost {
        statements_per_turn: cost.statements / writes,
        stored: built_nodes(store, wide.request.run_id).await == from + count,
        new_on_retry: again.into_iter().filter(|new| *new).count(),
    }
}

/// While the store's clock stands still, the worker running `wide` reports more node results after the first `from` than one writer turn applies, in one batch; whether the events it stored have strictly later times in the order they were sent.
async fn stamped_in_order(store: &ControlStore, wide: &RunClaim, from: usize) -> bool {
    let count = RUN_CHANGES_PER_TURN + 5;
    let authority = RunAuthority::Worker {
        run_id: wide.request.run_id,
        claim_id: wide.claim_id,
    };
    let changes = node_results(wide, (from, count));
    with_database_clock(Utc::now() + TimeDelta::hours(1), async {
        change_run_batch(store, (authority, &changes), None)
            .await
            .expect("batch");
    })
    .await;
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT occurred_at FROM recall_events WHERE run_id=$1 ORDER BY storage_id DESC LIMIT $2",
        vec![
            Parameter::Text(wide.request.run_id.to_string()),
            Parameter::Integer(i64::try_from(count).expect("count")),
        ],
    )
    .await
    .expect("read events");
    commit(transaction).await.expect("commit");
    let times: Vec<DateTime<Utc>> = rows
        .iter()
        .rev()
        .map(|row| {
            DateTime::parse_from_rfc3339(row["occurred_at"].as_str().expect("a time"))
                .expect("an RFC 3339 time")
                .with_timezone(&Utc)
        })
        .collect();
    times.len() == count && times.windows(2).all(|pair| pair[0] < pair[1])
}

/// For a wide member a worker runs, the cost of reporting `batches` node results in one batch each on a fresh `backend` store, and whether a batch longer than a turn keeps its times in order while the store's clock stands still.
pub(crate) async fn batch_turn_costs(
    backend: Backend,
    batches: (usize, usize),
) -> (BatchTurnCost, BatchTurnCost, bool) {
    let mut steps: BTreeMap<&'static str, StepCost> = BTreeMap::new();
    let width = batches.0 + batches.1 + RUN_CHANGES_PER_TURN + 5;
    let fixture = fresh(backend).await;
    let store = &fixture.store;
    let started = Box::pin(start(store, width, &mut steps)).await;
    renew(store, &started).await;
    let seed = claim(store, &started).await;
    finish(store, &seed, (NodeOutcome::Success, RunOutcome::Success)).await;
    renew(store, &started).await;
    advance(store, &started).await;
    renew(store, &started).await;
    let wide = claim(store, &started).await;
    report(store, &wide, RunChange::Started).await;
    let few = Box::pin(report_batch(store, &wide, (0, batches.0))).await;
    let many = Box::pin(report_batch(store, &wide, (batches.0, batches.1))).await;
    let ordered = Box::pin(stamped_in_order(store, &wide, batches.0 + batches.1)).await;
    close_test_store(fixture).await;
    (few, many, ordered)
}
