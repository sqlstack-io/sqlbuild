//! A job group of a seed member and a wide member of any number of nodes, ended as snapshot_files end them.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::types::RunChangeKind;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::costliest_writer_turn;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::{json_column, rows, snapshot};
use crate::runs::tests::test_types::{GroupFinishSummary, WideGroupEnd};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotInput;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::lifecycle::finished_failure::finished_failure;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::testing::{HOLD_CPU, LONGEST_HOLD, STATEMENTS};

/// The group's job key.
const WIDE_GROUP: &str = "wide_job_group";
/// The node columns a group run copies from its members.
const NODE_COLUMNS: &str = "n.node_key, n.status, n.rows_affected, n.table_rows, n.no_change_reason, n.error_code, n.skipped_because_of";

/// The key of the wide member's node at `index`.
pub(crate) fn wide_node(index: usize) -> String {
    format!("wide_{index:04}")
}

/// The group's snapshot: `seed_job` builds `seed`, then `wide_job` builds `width` nodes reading it and is skipped when the seed fails.
fn wide_group_snapshot(location: Uuid, width: usize) -> SnapshotInput {
    let mut input = snapshot(location);
    let model = input.nodes["customers"].clone();
    input.nodes.insert("seed".into(), model.clone());
    let wide: Vec<String> = (0..width).map(wide_node).collect();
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

/// The operator who requests and cancels the group.
fn operator() -> AuditContext {
    AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    }
}

/// A started run of the group whose wide member has `width` nodes: its location, its run ID and the scheduler's lease.
async fn started_wide_group(store: &ControlStore, width: usize) -> (Uuid, Uuid, SchedulerLease) {
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    publish_snapshot(store, &wide_group_snapshot(location, width))
        .await
        .expect("publish");
    let group = Uuid::now_v7();
    request_job_run(
        store,
        (&operator(), None),
        &JobRunRequest {
            run_id: group,
            location_id: location,
            target: "development".into(),
            job_key: WIDE_GROUP.into(),
            reason: "Build every product".into(),
            priority: 0,
            window: None,
            full_refresh: false,
            select: Vec::new(),
            exclude: Vec::new(),
        },
    )
    .await
    .expect("request group");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    advance(store, &lease, location).await;
    (location, group, lease)
}

/// One scheduler pass over the location's groups.
async fn advance(store: &ControlStore, lease: &SchedulerLease, location: Uuid) {
    advance_groups::<SqlRunHost>(store, lease, (&BTreeMap::new(), (location, "development")))
        .await
        .expect("advance groups");
}

/// The next member a worker claims, after a scheduler pass.
async fn next_member(store: &ControlStore, lease: &SchedulerLease, location: Uuid) -> RunClaim {
    advance(store, lease, location).await;
    claim_next_run::<SqlRunHost>(store, lease, &BTreeMap::new(), None)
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

/// The operator cancels a run.
pub(crate) async fn cancel_run(store: &ControlStore, run_id: Uuid) {
    let context = operator();
    change_run::<SqlRunHost>(
        store,
        RunAuthority::Operator(&context),
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id,
            claim_id: None,
            change: RunChange::CancelRequested {
                actor: context.actor.clone(),
                reason: "Cancel the products".into(),
            },
        },
    )
    .await
    .expect("cancel group");
}

/// A node finish as a worker reports it.
pub(crate) fn node_finished(
    node_key: &str,
    (outcome, rows_affected): (NodeOutcome, Option<i64>),
    (error_code, error_message, phase): (Option<&str>, Option<&str>, Option<&str>),
    skipped_because_of: Option<&str>,
) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
        rows_affected,
        table_rows: None,
        no_change_reason: None,
        error_code: error_code.map(str::to_owned),
        skipped_because_of: skipped_because_of.map(str::to_owned),
        error_message: error_message.map(str::to_owned),
        phase: phase.map(str::to_owned),
        action: None,
        warnings: Vec::new(),
        soft_skip: false,
    }
}

/// The member ends as `outcome`.
pub(crate) fn member_finished(outcome: RunOutcome) -> RunChange {
    RunChange::Finished {
        outcome,
        reason: "synthetic member ended".into(),
        reason_code: None,
        exit_code: Some(1),
        help: None,
    }
}

/// End the group's seed member as `seed`, then run its wide member `wide_runs` times, succeeding on every node, stored at once so a wide member costs no more to set up than a narrow one. Then the scheduler passes that end the group: the group's status, the statements those passes issued and how long they took.
pub(crate) async fn end_wide_group(
    store: &ControlStore,
    width: usize,
    (seed, wide_runs): ((NodeOutcome, RunOutcome), usize),
) -> WideGroupEnd {
    let (location, group, lease) = started_wide_group(store, width).await;
    let seed_member = next_member(store, &lease, location).await;
    finish(store, &seed_member, seed).await;
    for _ in 0..wide_runs {
        let wide = next_member(store, &lease, location).await;
        report(store, &wide, RunChange::Started).await;
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_run_nodes SET status='success', rows_affected=1 WHERE run_id=$1 AND kind='node'",
            vec![Parameter::Id(wide.request.run_id)],
        )
        .await
        .expect("every wide node succeeds");
        commit(transaction).await.expect("commit");
        report(store, &wide, member_finished(RunOutcome::Success)).await;
    }
    let ((issued, writer_turn), writer_held, writer_cpu) = LONGEST_HOLD
        .scope(
            Cell::new(Duration::ZERO),
            HOLD_CPU.scope(Cell::new((None, None)), async {
                let ended = costliest_writer_turn(STATEMENTS.scope(Cell::new(0), async {
                    for _ in 0..2 {
                        advance(store, &lease, location).await;
                    }
                    STATEMENTS.with(Cell::get)
                }))
                .await;
                (
                    ended,
                    LONGEST_HOLD.with(Cell::get),
                    HOLD_CPU.with(Cell::get).1,
                )
            }),
        )
        .await;
    let runs = list_runs(store, (location, "development"), 10)
        .await
        .expect("runs")
        .runs;
    let status = runs
        .iter()
        .find(|run| run.run_id == group)
        .expect("group")
        .status;
    let wide = rows(
        store,
        "SELECT node_counts_json FROM sqb_runs WHERE parent_run_id=$1 AND job_key='wide_job'",
        vec![Parameter::Id(group)],
    )
    .await;
    let recorded = rows(
        store,
        "SELECT n.node_key FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
         WHERE r.parent_run_id=$1 AND r.job_key='wide_job' AND n.kind='node' AND n.status='skipped' \
         AND n.skipped_because_of='seed' AND n.ended_at IS NOT NULL AND n.finished_storage_id IS NOT NULL \
         AND n.changed_storage_id=n.finished_storage_id",
        vec![Parameter::Id(group)],
    )
    .await;
    WideGroupEnd {
        status,
        statements: issued,
        writer_turn,
        writer_held,
        writer_cpu,
        wide_counts: serde_json::from_value(json_column(&wide[0]["node_counts_json"]))
            .expect("wide counts"),
        recorded_skips: recorded.len(),
    }
}

/// Once the seed and the wide member succeeded, mark the group's `wide_0002` node finished as a stray writer might, then let the scheduler try to end the group: its refusal, and the group's status and node statuses after it.
pub(crate) async fn end_with_a_finished_group_node(
    store: &ControlStore,
) -> (String, RunStatus, Vec<(String, String)>) {
    let mut reports = vec![RunChange::Started];
    reports.extend((0..4).map(|index| {
        node_finished(
            &wide_node(index),
            (NodeOutcome::Success, Some(1)),
            (None, None, None),
            None,
        )
    }));
    reports.push(member_finished(RunOutcome::Success));
    let (location, group, lease, _) = running_wide_member(store, reports).await;
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_run_nodes SET status='success' WHERE run_id=$1 AND node_key=$2",
        vec![Parameter::Id(group), Parameter::Text(wide_node(2))],
    )
    .await
    .expect("finish one group node early");
    commit(transaction).await.expect("commit");
    let refusal =
        advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), (location, "development")))
            .await
            .expect_err("the scheduler refuses to finish a finished node");
    let ended = list_runs(store, (location, "development"), 10)
        .await
        .expect("runs")
        .runs
        .into_iter()
        .find(|run| run.run_id == group)
        .expect("group");
    let own = rows(
        store,
        "SELECT n.node_key, n.status FROM sqb_run_nodes n WHERE n.run_id=$1 AND n.kind='node' ORDER BY n.node_key",
        vec![Parameter::Id(group)],
    )
    .await;
    (
        refusal.to_string(),
        ended.status,
        own.iter().map(node_status).collect(),
    )
}

/// A group of four wide nodes whose seed succeeded and whose wide member has reported `reports`: its location, its run ID, the scheduler's lease and the wide member's claim.
async fn running_wide_member(
    store: &ControlStore,
    reports: Vec<RunChange>,
) -> (Uuid, Uuid, SchedulerLease, RunClaim) {
    let (location, group, lease) = started_wide_group(store, 4).await;
    let seed = next_member(store, &lease, location).await;
    finish(store, &seed, (NodeOutcome::Success, RunOutcome::Success)).await;
    let wide = next_member(store, &lease, location).await;
    for change in reports {
        report(store, &wide, change).await;
    }
    (location, group, lease, wide)
}

/// What the group stores once its wide member, having reported `reports`, ends and the scheduler ends the group.
pub(crate) async fn end_reporting(
    store: &ControlStore,
    reports: Vec<RunChange>,
) -> GroupFinishSummary {
    let (location, group, lease, _) = running_wide_member(store, reports).await;
    for _ in 0..2 {
        advance(store, &lease, location).await;
    }
    group_summary(store, (location, group)).await
}

/// What the group stores once the operator cancels it while its wide member runs, having reported `reports`, the member ends cancelled and the scheduler ends the group; and whether the scheduler's pass after the cancel asked the running member to cancel, before it ended.
pub(crate) async fn end_cancelling(
    store: &ControlStore,
    reports: Vec<RunChange>,
) -> (GroupFinishSummary, bool) {
    let (location, group, lease, wide) = running_wide_member(store, reports).await;
    cancel_run(store, group).await;
    advance(store, &lease, location).await;
    let asked = rows(
        store,
        "SELECT run_id FROM sqb_runs WHERE run_id=$1 AND cancel_requested_at IS NOT NULL",
        vec![Parameter::Id(wide.request.run_id)],
    )
    .await;
    report(store, &wide, member_finished(RunOutcome::Cancelled)).await;
    for _ in 0..2 {
        advance(store, &lease, location).await;
    }
    (
        group_summary(store, (location, group)).await,
        !asked.is_empty(),
    )
}

/// What ended group run `group` stores of its nodes.
async fn group_summary(
    store: &ControlStore,
    (location, group): (Uuid, Uuid),
) -> GroupFinishSummary {
    let ended = list_runs(store, (location, "development"), 10)
        .await
        .expect("runs")
        .runs
        .into_iter()
        .find(|run| run.run_id == group)
        .expect("group");
    let members = rows(
        store,
        &format!(
            "SELECT {NODE_COLUMNS} FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
             WHERE r.parent_run_id=$1 AND n.kind='node' ORDER BY n.node_key"
        ),
        vec![Parameter::Id(group)],
    )
    .await;
    let own = rows(
        store,
        &format!(
            "SELECT {NODE_COLUMNS} FROM sqb_run_nodes n WHERE n.run_id=$1 AND n.kind='node' ORDER BY n.node_key"
        ),
        vec![Parameter::Id(group)],
    )
    .await;
    let unfinished = rows(
        store,
        "SELECT n.node_key FROM sqb_run_nodes n WHERE n.run_id=$1 AND n.kind='node' \
         AND (n.finished_storage_id IS NULL OR n.ended_at IS NULL)",
        vec![Parameter::Id(group)],
    )
    .await;
    let finished = rows(
        store,
        "SELECT e.payload FROM sqb_run_nodes n JOIN recall_events e ON e.storage_id=n.finished_storage_id \
         WHERE n.run_id=$1 AND n.node_key=$2 AND n.kind='node'",
        vec![Parameter::Id(group), Parameter::Text(wide_node(1))],
    )
    .await;
    let links = rows(
        store,
        "SELECT n.node_key, n.changed_storage_id, n.finished_storage_id, e.payload FROM sqb_run_nodes n \
         JOIN recall_events e ON e.storage_id=n.finished_storage_id WHERE n.run_id=$1 AND n.kind='node'",
        vec![Parameter::Id(group)],
    )
    .await;
    let sequences: Vec<i64> = rows(
        store,
        "SELECT invocation_sequence FROM recall_events WHERE invocation_id=$1 ORDER BY storage_id",
        vec![Parameter::Text(format!("scheduler/{group}"))],
    )
    .await
    .iter()
    .map(|row| row["invocation_sequence"].as_i64().expect("sequence"))
    .collect();
    GroupFinishSummary {
        status: ended.status,
        statuses: own.iter().map(node_status).collect(),
        counts: ended.node_counts_json,
        copies_members: own == members,
        unfinished: unfinished.len(),
        failure: finished_failure::<RunChange>(&json_column(&finished[0]["payload"]))
            .expect("stored finish"),
        own_events: links.len() == own.len() && links.iter().all(finishes_own_event),
        sequences_in_order: sequences.iter().copied().eq(0..sequences.len() as i64),
    }
}

/// What a group of four wide nodes stores once its seed succeeded and its wide member ended with `statuses` on them.
pub(crate) fn summary(
    status: RunStatus,
    statuses: [&str; 4],
    failure: (Option<&str>, Option<&str>),
) -> GroupFinishSummary {
    let mut nodes: Vec<(String, String)> = vec![("seed".into(), "success".into())];
    nodes.extend((0..4).map(wide_node).zip(statuses.map(str::to_owned)));
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for (_, node_status) in &nodes {
        *counts.entry(node_status.clone()).or_default() += 1;
    }
    GroupFinishSummary {
        status,
        statuses: nodes,
        counts,
        copies_members: true,
        unfinished: 0,
        failure: (failure.0.map(str::to_owned), failure.1.map(str::to_owned)),
        own_events: true,
        sequences_in_order: true,
    }
}

/// Whether a node row's stored finish is its own node's finish, and its last change that finish.
fn finishes_own_event(row: &Value) -> bool {
    let change = RunChange::stored(&json_column(&row["payload"])).expect("stored change");
    change.as_ref().and_then(RunChange::node_key) == row["node_key"].as_str()
        && row["changed_storage_id"] == row["finished_storage_id"]
}

/// A node row's key and status.
fn node_status(row: &Value) -> (String, String) {
    (
        row["node_key"].as_str().expect("key").into(),
        row["status"].as_str().expect("status").into(),
    )
}
