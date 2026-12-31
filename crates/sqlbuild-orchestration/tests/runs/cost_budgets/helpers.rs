//! The store statements and the longest writer-lock hold of each scheduler step and heavy write on a job group, whatever its size.

use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::helpers::begun;
use crate::authorization::tests::role_helpers::{credentials, role_fixture};
use crate::control_store::tests::store_helpers::{
    close_test_store, costliest_writer_turn, open_test_store,
};
use crate::control_store::tests::store_test_types::{Backend, TestStore};
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::retry_helpers::request_member_cancel;
use crate::runs::tests::retry_helpers::request_member_retry;
use crate::runs::tests::test_types::{BatchTurnCost, MemberTurnCost, Started, StepCost};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, store_old_documents};
use crate::snapshots::_helpers::whole_snapshot::DECODED;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::models::SnapshotInput;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::constants::RUN_CHANGES_PER_TURN;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::change_run_batch::change_run_batch;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::groups::advance_group::advance_group;
use dagnet_server::runs::main::lifecycle::fail_unreadable_group_page::fail_unreadable_group_page;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{CancelMemberRequest, RetryMemberRequest, RetryMemberScope};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::testing::with_database_clock;
use dagnet_store::store::testing::{LONGEST_HOLD, STATEMENTS};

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

/// Publish the group `group_key` of `snapshot` for a fresh location, measured as `publish the group`, plan it, and request its run, measured as `request a group run`, then admit it, measured as `admit the group`.
async fn start(
    store: &ControlStore,
    (group_key, snapshot): (&str, impl FnOnce(Uuid) -> SnapshotInput),
    costs: &mut BTreeMap<&'static str, StepCost>,
) -> Started {
    let roles = role_fixture(store).await;
    let (published, cost) = measured(publish_snapshot(store, &snapshot(roles.location_id))).await;
    let published = published.expect("publish");
    costs.insert("publish the group", cost);
    let group = Uuid::now_v7();
    let request = JobRunRequest {
        run_id: group,
        location_id: roles.location_id,
        target: "development".into(),
        job_key: group_key.into(),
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
    advance_groups::<SqlRunHost>(
        store,
        &started.lease,
        (&BTreeMap::new(), (started.location, "development")),
    )
    .await
    .expect("advance groups");
}

/// The next member a worker claims.
async fn claim(store: &ControlStore, started: &Started) -> RunClaim {
    claim_next_run::<SqlRunHost>(store, &started.lease, &BTreeMap::new(), None)
        .await
        .expect("claim")
        .expect("a member is claimable")
}

/// The worker running `claim` reports `change`.
async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    change_run::<SqlRunHost>(
        store,
        RunAuthority::RunProcess {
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
            help: None,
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
    let started = start(
        store,
        (WIDE_GROUP, |location| wide_group_snapshot(location, width)),
        costs,
    )
    .await;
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
        change_run::<SqlRunHost>(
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
    let started = start(
        store,
        (WIDE_GROUP, |location| wide_group_snapshot(location, width)),
        costs,
    )
    .await;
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
async fn fresh(backend: Backend) -> crate::control_store::tests::store_test_types::TestStore {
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

/// How many of `run`'s nodes ended successfully.
async fn successful_nodes(store: &ControlStore, run: Uuid) -> usize {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS ended FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status='success'",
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

/// The worker running `wide` reports the nodes `from..from + count` as built, one change each.
fn node_results(wide: &RunClaim, (from, count): (usize, usize)) -> Vec<RunChangeRequest> {
    (from..from + count)
        .map(|index| RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: wide.request.run_id,
            claim_id: Some(wide.claim_id),
            change: RunChange::NodeFinished {
                node_key: format!("wide_{index:04}"),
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
        })
        .collect()
}

/// The worker running `wide` reports `count` node results after the first `from`, in one batch, measured; then sends the same batch again.
async fn report_batch(
    store: &ControlStore,
    wide: &RunClaim,
    (from, count): (usize, usize),
) -> BatchTurnCost {
    let authority = RunAuthority::RunProcess {
        run_id: wide.request.run_id,
        claim_id: wide.claim_id,
    };
    let changes = node_results(wide, (from, count));
    let ((applied, turns), cost) = measured(begun(change_run_batch::<SqlRunHost>(
        store,
        (authority, &changes),
        None,
    )))
    .await;
    assert!(
        applied.expect("batch").iter().all(|new| *new),
        "a first batch is new"
    );
    let writes = turns
        .iter()
        .filter(|mode| matches!(mode, TransactionMode::Write))
        .count();
    let again = change_run_batch::<SqlRunHost>(store, (authority, &changes), None)
        .await
        .expect("batch again");
    BatchTurnCost {
        statements_per_turn: cost.statements / writes,
        stored: successful_nodes(store, wide.request.run_id).await == from + count,
        new_on_retry: again.into_iter().filter(|new| *new).count(),
    }
}

/// While the store's clock stands still, the worker running `wide` reports more node results after the first `from` than one writer turn applies, in one batch; whether the events it stored have strictly later times in the order they were sent.
async fn stamped_in_order(store: &ControlStore, wide: &RunClaim, from: usize) -> bool {
    let count = RUN_CHANGES_PER_TURN + 5;
    let authority = RunAuthority::RunProcess {
        run_id: wide.request.run_id,
        claim_id: wide.claim_id,
    };
    let changes = node_results(wide, (from, count));
    with_database_clock(Utc::now() + TimeDelta::hours(1), async {
        change_run_batch::<SqlRunHost>(store, (authority, &changes), None)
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
    let started = Box::pin(start(
        store,
        (WIDE_GROUP, |location| wide_group_snapshot(location, width)),
        &mut steps,
    ))
    .await;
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

/// The group's snapshot with `members` member jobs, each building one node of its own.
fn member_group_snapshot(location: Uuid, members: usize) -> SnapshotInput {
    let mut input = snapshot(location);
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    let mut jobs = serde_json::Map::new();
    let mut group_jobs = serde_json::Map::new();
    let mut selection = Vec::new();
    for index in 0..members {
        let key = format!("member_{index:04}");
        input.nodes.insert(key.clone(), model.clone());
        jobs.insert(
            format!("{key}_job"),
            json!({"description": "Build one product", "selection": [key]}),
        );
        group_jobs.insert(format!("{key}_job"), json!([]));
        selection.push(key);
    }
    input
        .documents
        .insert("jobs".into(), serde_json::Value::Object(jobs));
    input.documents.insert(
        "groups".into(),
        json!({WIDE_GROUP: {
            "description": "Every product",
            "selection": selection,
            "jobs": group_jobs,
        }}),
    );
    input
}

/// On a fresh `backend` store, a group of `members` member jobs requested and admitted under a scheduler lease, whose snapshot has since become unreadable: the store, the lease, the group and its location.
async fn unreadable_group(
    backend: Backend,
    members: usize,
) -> (TestStore, SchedulerLease, Uuid, Uuid) {
    let fixture = open_test_store(backend).await.expect("required backend");
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let roles = role_fixture(store).await;
    publish_snapshot(store, &member_group_snapshot(roles.location_id, members))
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
    request_job_run(store, (&roles.context, None), &request)
        .await
        .expect("request group");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    advance_groups::<SqlRunHost>(
        store,
        &lease,
        (&BTreeMap::new(), (roles.location_id, "development")),
    )
    .await
    .expect("admit the group");
    store_old_documents(store, "project").await;
    (fixture, lease, group, roles.location_id)
}

/// How many of group `group` and its members hold each status, as `kind status`, with ` cancelling` after an unfinished run asked to cancel.
async fn group_statuses(store: &ControlStore, group: Uuid) -> BTreeMap<String, usize> {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT kind, status, CASE WHEN cancel_requested_at IS NOT NULL \
         AND status IN ('queued','launched','running','unresponsive') THEN ' cancelling' ELSE '' END AS cancelling, \
         COUNT(*) AS runs FROM sqb_runs WHERE run_id=$1 OR parent_run_id=$1 GROUP BY 1, 2, 3",
        vec![Parameter::Id(group)],
    )
    .await
    .expect("read statuses");
    commit(transaction).await.expect("commit");
    rows.iter()
        .map(|row| {
            let kind = row["kind"].as_str().expect("a kind");
            let status = row["status"].as_str().expect("a status");
            let cancelling = row["cancelling"].as_str().expect("a marker");
            let runs = row["runs"]
                .as_u64()
                .and_then(|runs| usize::try_from(runs).ok());
            (
                format!("{kind} {status}{cancelling}"),
                runs.expect("a count"),
            )
        })
        .collect()
}

/// On a fresh `backend` store, a group of `members` member jobs is requested and admitted, then its snapshot becomes unreadable and the scheduler passes over it once: the statements of that pass's costliest writer turn, and the statuses its members and the group then hold.
pub(crate) async fn unreadable_group_turn(
    backend: Backend,
    members: usize,
) -> (usize, BTreeMap<String, usize>) {
    let (fixture, lease, group, location) = unreadable_group(backend, members).await;
    let store = &fixture.store;
    let ((), (statements, _)) = costliest_writer_turn(async {
        advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), (location, "development")))
            .await
            .expect("fail the group");
    })
    .await;
    let statuses = group_statuses(store, group).await;
    close_test_store(fixture).await;
    (statements, statuses)
}

/// Lock the parent between the last cancellation and the separate failure turn.
pub(crate) async fn locked_unreadable_group() -> (BTreeMap<String, usize>, BTreeMap<String, usize>)
{
    let (fixture, lease, group, location) = unreadable_group(Backend::Postgres, 1).await;
    let store = &fixture.store;
    fail_unreadable_group_page::<crate::runs::models::SqlRunHost>(store, &lease, group)
        .await
        .expect("cancel the member");
    let ControlStore::Postgres(pool) = store else {
        unreachable!()
    };
    let mut lock = pool.begin().await.expect("independent session");
    sqlx_core::query::query("SELECT run_id FROM sqb_runs WHERE run_id=$1 FOR NO KEY UPDATE")
        .bind(group)
        .fetch_one(&mut *lock)
        .await
        .expect("lock the parent");
    let turn = tokio::time::timeout(
        Duration::from_secs(3),
        fail_unreadable_group_page::<crate::runs::models::SqlRunHost>(store, &lease, group),
    )
    .await;
    lock.rollback().await.expect("release the parent");
    let skipped = group_statuses(store, group).await;
    advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), (location, "development")))
        .await
        .expect("resume the group");
    let resumed = group_statuses(store, group).await;
    close_test_store(fixture).await;
    turn.expect("failure turn waited for the locked parent")
        .expect("skip locked parent");
    (skipped, resumed)
}

/// On a fresh `backend` store, a group of `members` member jobs whose snapshot became unreadable: the statuses after the scheduler fails one page of it and stops, whether that page left members for another turn, and the statuses after the next scheduler pass, together with whether that pass's claim then launched anything.
pub(crate) async fn interrupted_unreadable_group(
    backend: Backend,
    members: usize,
) -> (
    (BTreeMap<String, usize>, bool),
    (BTreeMap<String, usize>, bool),
) {
    let (fixture, lease, group, location) = unreadable_group(backend, members).await;
    let store = &fixture.store;
    let more = fail_unreadable_group_page::<crate::runs::models::SqlRunHost>(store, &lease, group)
        .await
        .expect("fail one page");
    let stopped = group_statuses(store, group).await;
    let scope = (location, "development");
    advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), scope))
        .await
        .expect("resume the group");
    let claimed = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), scope)
        .await
        .expect("claim")
        .is_some();
    let resumed = group_statuses(store, group).await;
    close_test_store(fixture).await;
    ((stopped, more), (resumed, claimed))
}

/// The group of many members: `seed_job` builds `seed`, then each of `members` jobs builds one node reading it and is skipped when the seed fails.
fn seeded_member_group_snapshot(location: Uuid, members: usize) -> SnapshotInput {
    let mut input = snapshot(location);
    // The role fixture published the location's first generation.
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    input.nodes.insert("seed".into(), model.clone());
    let mut jobs = serde_json::Map::new();
    let mut order = serde_json::Map::new();
    let mut failure = serde_json::Map::new();
    let mut selection = vec!["seed".to_owned()];
    jobs.insert(
        "seed_job".into(),
        json!({"description": "Load the seed", "selection": ["seed"]}),
    );
    order.insert("seed_job".into(), json!([]));
    for index in 0..members {
        let (key, job) = (
            format!("member_{index:03}"),
            format!("member_job_{index:03}"),
        );
        let mut node = model.clone();
        node.definition["deps"] = json!(["seed"]);
        input.nodes.insert(key.clone(), node);
        jobs.insert(
            job.clone(),
            json!({"description": "Build one product", "selection": [key]}),
        );
        order.insert(job.clone(), json!(["seed_job"]));
        failure.insert(job, json!("skip"));
        selection.push(key);
    }
    input.documents.insert("jobs".into(), json!(jobs));
    input.documents.insert(
        "groups".into(),
        json!({MEMBER_GROUP: {
            "description": "Seed, then every product on its own",
            "selection": selection,
            "jobs": order,
            "dependency_failure": failure
        }}),
    );
    input
}

/// The group of many members' job key.
const MEMBER_GROUP: &str = "member_job_group";

/// The statements of one scheduler writer turn over the group and the rows they returned, then the scheduler's next pass.
async fn one_turn_then_a_pass(store: &ControlStore, started: &Started) -> (usize, usize) {
    renew(store, started).await;
    let (((), rows), cost) = measured(dagnet_store::store::testing::ROWS.scope(
        Cell::new(0),
        async {
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = advance_group::<crate::runs::models::SqlRunHost>(
                transaction,
                (started.group, None, None),
                &BTreeMap::new(),
                None,
            )
            .await
            .expect("advance the group");
            commit(transaction).await.expect("commit");
            ((), dagnet_store::store::testing::ROWS.with(Cell::get))
        },
    ))
    .await;
    advance(store, started).await;
    (cost.statements, rows)
}

/// Retry a failed seed with many skipped dependents, while another worker is still active.
pub(crate) async fn retry_writer_cost(members: usize) -> (usize, Duration) {
    let fixture = fresh(Backend::Postgres).await;
    let store = &fixture.store;
    let snapshot = |location| {
        let mut input = seeded_member_group_snapshot(location, members);
        for index in 0..members {
            let node = format!("other_{index:03}");
            input
                .nodes
                .insert(node.clone(), input.nodes["member_000"].clone());
            let job = format!("other_job_{index:03}");
            input.documents.get_mut("jobs").expect("jobs")[&job] =
                json!({"description": "Build another product", "selection": [node]});
            let group = &mut input.documents.get_mut("groups").expect("groups")[MEMBER_GROUP];
            group["jobs"][job] = json!(["seed_job"]);
            group["selection"]
                .as_array_mut()
                .expect("selection")
                .push(json!(node));
        }
        input
    };
    let started = start(store, (MEMBER_GROUP, snapshot), &mut BTreeMap::new()).await;
    let seed = claim(store, &started).await;
    finish(store, &seed, (NodeOutcome::Failed, RunOutcome::Failed)).await;
    advance(store, &started).await;
    assert_eq!(
        members_ended(store, started.group, "skipped").await,
        members
    );
    let worker = claim(store, &started).await;
    report(store, &worker, RunChange::Started).await;
    for _ in 1..members {
        let sibling = claim(store, &started).await;
        report(store, &sibling, RunChange::Started).await;
    }
    let (context, person) = &started.person;
    let retry = RetryMemberRequest {
        run_id: Uuid::now_v7(),
        job_group_run_id: started.group,
        job_key: "seed_job".into(),
        scope: RetryMemberScope::UnfinishedNodes,
        reason: "Retry the seed".into(),
    };
    let competing = RetryMemberRequest {
        run_id: Uuid::now_v7(),
        ..retry.clone()
    };
    let blocker = begin(store, TransactionMode::Write).await.expect("writer");
    let activity = store
        .writer_activity()
        .expect("activity")
        .expect("writer gate");
    let attempt = |request| {
        measured(costliest_writer_turn(request_member_retry(
            store,
            (context, *person),
            request,
        )))
    };
    let load = async {
        for _ in 0..1000 {
            let 0..=1 = activity.waiting.load(std::sync::atomic::Ordering::Relaxed) else {
                break;
            };
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            activity.waiting.load(std::sync::atomic::Ordering::Relaxed),
            2,
            "both retries prepared against the same failed member"
        );
        tokio::time::timeout(Duration::from_secs(2), async {
            dagnet_server::health::models::Liveness::from(store)
                .heartbeat::<crate::runs::models::SqlRunHost>(
                    (worker.request.run_id, worker.claim_id),
                    Default::default(),
                )
                .await
                .expect("heartbeat");
            renew(store, &started).await;
        })
        .await
        .expect("worker and scheduler stay live while both retries wait");
        commit(blocker).await.expect("release the writer");
    };
    let (first, second, ()) = tokio::join!(attempt(&retry), attempt(&competing), load);
    let mut results = [first, second];
    results.sort_by_key(|((result, _), _)| result.is_err());
    let [winner, loser] = results;
    let ((result, (statements, _)), cost) = winner;
    assert!(result.expect("one retry succeeds"));
    assert!(
        loser
            .0
            .0
            .expect_err("the stale retry must not publish")
            .to_string()
            .contains("hasn't started yet")
    );
    assert_eq!(
        members_ended(store, started.group, "running").await,
        members
    );
    assert_eq!(
        members_ended(store, started.group, "queued").await,
        members + 1
    );
    close_test_store(fixture).await;
    (statements, cost.hold)
}

/// How many of the group's member runs ended `status`.
async fn members_ended(store: &ControlStore, group: Uuid, status: &str) -> usize {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS ended FROM sqb_runs WHERE parent_run_id=$1 AND status=$2",
        vec![Parameter::Id(group), Parameter::Text(status.into())],
    )
    .await
    .expect("count members");
    commit(transaction).await.expect("commit");
    rows[0]["ended"]
        .as_i64()
        .and_then(|ended| usize::try_from(ended).ok())
        .expect("a count")
}

/// For a group of `members` jobs after its seed on a fresh `backend` store: the turn that cancels them once a person cancels the group, `cancel the group's members`, and the turn that skips them once the seed fails, `skip the members of a failed seed`.
pub(crate) async fn member_turn_costs(
    backend: Backend,
    members: usize,
) -> BTreeMap<&'static str, MemberTurnCost> {
    let mut costs: BTreeMap<&'static str, MemberTurnCost> = BTreeMap::new();
    let mut steps: BTreeMap<&'static str, StepCost> = BTreeMap::new();
    let group = (MEMBER_GROUP, |location| {
        seeded_member_group_snapshot(location, members)
    });
    let fixture = fresh(backend).await;
    let store = &fixture.store;
    let started = Box::pin(start(store, group, &mut steps)).await;
    let (context, _) = &started.person;
    change_run::<SqlRunHost>(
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
    let (statements, rows) = Box::pin(one_turn_then_a_pass(store, &started)).await;
    costs.insert(
        "cancel the group's members",
        MemberTurnCost {
            statements,
            rows,
            every_member_ended: members_ended(store, started.group, "cancelled").await
                == members + 1,
        },
    );
    close_test_store(fixture).await;
    let fixture = fresh(backend).await;
    let store = &fixture.store;
    let started = Box::pin(start(store, group, &mut steps)).await;
    renew(store, &started).await;
    let seed = claim(store, &started).await;
    finish(store, &seed, (NodeOutcome::Failed, RunOutcome::Failed)).await;
    let (statements, rows) = Box::pin(one_turn_then_a_pass(store, &started)).await;
    costs.insert(
        "skip the members of a failed seed",
        MemberTurnCost {
            statements,
            rows,
            every_member_ended: members_ended(store, started.group, "skipped").await == members,
        },
    );
    close_test_store(fixture).await;
    costs
}

/// The statements publishing `nodes` models issues when each model's raw and compiled SQL are `sql_bytes` of text no other model shares, and whether the published snapshot reads every model back unchanged.
pub(crate) async fn publication_statements(
    backend: Backend,
    (nodes, sql_bytes): (usize, usize),
) -> (usize, bool) {
    let fixture = fresh(backend).await;
    let store = &fixture.store;
    let roles = role_fixture(store).await;
    let mut input = snapshot(roles.location_id);
    // The role fixture published the location's first generation.
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    for index in 0..nodes {
        let mut node = model.clone();
        let payload = distinct_text(index, sql_bytes);
        node.raw_sql = Some(format!("select '{payload}' as payload"));
        node.compiled_sql = Some(format!("select '{payload}' as payload -- compiled"));
        input.nodes.insert(format!("bulky_{index:02}"), node);
    }
    let (published, cost) = measured(publish_snapshot(store, &input)).await;
    published.expect("publish");
    let current = current_snapshot(store, roles.location_id, "development")
        .await
        .expect("read")
        .expect("current snapshot");
    let whole = input
        .nodes
        .iter()
        .all(|(key, node)| current.nodes.get(key) == Some(node));
    close_test_store(fixture).await;
    (cost.statements, whole)
}

/// `bytes` of hexadecimal text without repeats, different for each `seed`, so gzip shrinks it by half at most.
fn distinct_text(seed: usize, bytes: usize) -> String {
    std::iter::successors(Some(sha256_hex(seed.to_string().as_bytes())), |link| {
        Some(sha256_hex(link.as_bytes()))
    })
    .flat_map(String::into_bytes)
    .take(bytes)
    .map(char::from)
    .collect()
}

/// On a fresh `backend` store, the statements a person's request for a run of a group of `members` member jobs issues.
pub(crate) async fn group_request_statements(backend: Backend, members: usize) -> usize {
    let fixture = open_test_store(backend).await.expect("required backend");
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let roles = role_fixture(store).await;
    let published = publish_snapshot(store, &member_group_snapshot(roles.location_id, members))
        .await
        .expect("publish");
    snapshot_nodes(store, published.snapshot_id)
        .await
        .expect("decode");
    let request = JobRunRequest {
        run_id: Uuid::now_v7(),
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
    let (requested, cost) =
        measured(request_job_run(store, (&roles.context, None), &request)).await;
    requested.expect("request group");
    close_test_store(fixture).await;
    cost.statements
}
