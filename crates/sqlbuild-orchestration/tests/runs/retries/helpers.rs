//! Worker reports and automatic-retry reads through the public run lifecycle.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{
    RunChange, RunChangeRequest, RunClaim, RunFamily, RunNodeChanges, RunNodeRecord, RunRecord,
};
use crate::runs::tests::helpers::{json_column, rows};
use crate::runs::tests::test_types::MemberRetryGroup;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::lifecycle::node_changes_in::node_changes_in;
use dagnet_server::runs::main::lifecycle::run_family_in::run_family_in;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_server::runs::main::requests::cancel_member_in::cancel_member_in;
use dagnet_server::runs::main::requests::member_retry_in::member_retry_in;
use dagnet_server::runs::models::RetryMemberRequest;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{CancelMemberRequest, RetryMemberScope};
use dagnet_server::runs::models::{NodeOutcome, RunReasonCode};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// The worker of `claim` reports `change`, boxed so a test awaiting many reports keeps a small debug stack frame.
pub(crate) async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    Box::pin(change_run::<SqlRunHost>(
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
    ))
    .await
    .expect("worker fact");
}

pub(crate) fn node_finished(node_key: &str, outcome: NodeOutcome) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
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
    }
}

/// The automatic retries of `source_run_id`: their status and selection, oldest first.
pub(crate) async fn retries_of(
    store: &ControlStore,
    source_run_id: Uuid,
) -> Vec<(String, Vec<String>)> {
    rows(
        store,
        "SELECT status, selection_json FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by='system:retry' ORDER BY queued_at, run_id",
        vec![Parameter::Id(source_run_id)],
    )
    .await
    .iter()
    .map(|row| {
        let selection = json_column(&row["selection_json"]);
        (
            row["status"].as_str().unwrap_or_default().to_owned(),
            serde_json::from_value(selection).expect("selection"),
        )
    })
    .collect()
}

/// The messages of the events recorded on `run_id`, oldest first, as a person reads them.
pub(crate) async fn messages_of(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    (location, run_id): (Uuid, Uuid),
) -> Vec<String> {
    read_person_run_events::<Action, SqlRunHost>(
        store,
        (context, admin),
        ((location, "development", run_id), (0, 1000, &[])),
        DefaultRole::None,
    )
    .await
    .expect("events")
    .expect("run")
    .into_iter()
    .filter_map(|event| event.message)
    .collect()
}

/// DuckShop's member-retry group published for the roles fixture's location, its group run started and its staging member claimed. Without `retries` the staging job has no `[retry]` policy; the support person holds `support_grants`.
pub(crate) async fn start_member_retry_group(
    store: &ControlStore,
    (retries, support_grants): (bool, serde_json::Value),
) -> crate::runs::tests::test_types::MemberRetryGroup {
    start_group_case(
        store,
        ("member_retry_request.json", retries, support_grants),
    )
    .await
}

/// The DuckShop orchestration `case` published for the roles fixture's location, with inventory and orders reading customers unless its `node_deps` say otherwise, its group run started and its first ready member claimed. Without `retries` no job has a `[retry]` policy; the support person holds `support_grants`.
pub(crate) async fn start_group_case(
    store: &ControlStore,
    (case, retries, support_grants): (&str, bool, serde_json::Value),
) -> crate::runs::tests::test_types::MemberRetryGroup {
    use std::collections::BTreeMap;

    use serde_json::json;

    use crate::authorization::tests::role_helpers::{SUPPORT_ROLE, credentials, role_fixture};
    use crate::runs::main::requests::request_job_run::request_job_run;
    use crate::runs::models::JobRunRequest;
    use crate::scheduler::tests::contracts::helpers::acquire_lease;
    use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
    use dagnet_server::runs::main::execution::advance_groups::advance_groups;
    use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;

    let roles = role_fixture(store).await;
    let mut input = crate::runs::tests::helpers::snapshot(roles.location_id);
    input.generation = 2;
    for node in ["inventory", "orders"] {
        input.nodes.get_mut(node).expect("node").definition["deps"] = json!(["customers"]);
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration")
        .join(case);
    let mut case: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop case"))
            .expect("orchestration case");
    for job in case["jobs"].as_object_mut().expect("jobs").values_mut() {
        job.as_object_mut()
            .expect("job")
            .retain(|key, _| retries || key != "on_failure");
    }
    for (node, deps) in case["node_deps"].as_object().into_iter().flatten() {
        input.nodes.get_mut(node).expect("node").definition["deps"] = deps.clone();
    }
    input.documents.insert("jobs".into(), case["jobs"].clone());
    input
        .documents
        .insert("groups".into(), case["groups"].clone());
    input.documents.insert(
        "roles".into(),
        json!({SUPPORT_ROLE: {"description": "Answer order questions", "grants": support_grants}}),
    );
    publish_snapshot(store, &input).await.expect("publish");
    let group = Uuid::now_v7();
    request_job_run(
        store,
        (&roles.context, None),
        &JobRunRequest {
            run_id: group,
            location_id: roles.location_id,
            target: "development".into(),
            job_key: "nightly_job_group".into(),
            reason: "Build the nightly group".into(),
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
    let scope = (roles.location_id, "development");
    advance_groups::<SqlRunHost>(store, &lease, (&BTreeMap::new(), scope))
        .await
        .expect("start group");
    let staging = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), Some(scope))
        .await
        .expect("claim staging")
        .expect("staging ready");
    crate::runs::tests::test_types::MemberRetryGroup {
        people: (
            credentials(&roles.administrator),
            credentials(&roles.member),
        ),
        bearer: roles.administrator.bearer.clone(),
        context: roles.context,
        location_id: roles.location_id,
        group,
        lease,
        staging,
    }
}

/// A person's retry of `job_key` inside the group run, as its administrator or as the support person.
pub(crate) fn member_retry(
    group: &crate::runs::tests::test_types::MemberRetryGroup,
    (job_key, scope): (&str, dagnet_server::runs::models::RetryMemberScope),
) -> dagnet_server::runs::models::RetryMemberRequest {
    dagnet_server::runs::models::RetryMemberRequest {
        run_id: Uuid::now_v7(),
        job_group_run_id: group.group,
        job_key: job_key.into(),
        scope,
        reason: "Retried from the web UI".into(),
    }
}

/// How a member retry was refused, without a denial's decision ID; empty when it wasn't.
pub(crate) fn refusal(result: Result<bool, dagnet_store::store::errors::ControlError>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .and_then(|text| text.split("; decision ").next().map(str::to_owned))
        .unwrap_or_default()
}

/// The support person may only view orders.
pub(crate) fn view_only() -> serde_json::Value {
    serde_json::json!([crate::authorization::tests::role_helpers::orders_grant(
        serde_json::json!(["view"]),
        &["orders"]
    )])
}

/// The support person may view and rerun only `nodes`.
pub(crate) fn rerun_only(nodes: &[&str]) -> serde_json::Value {
    serde_json::json!([crate::authorization::tests::role_helpers::orders_grant(
        serde_json::json!(["view", "run.rerun"]),
        nodes
    )])
}

/// The worker of `claim` runs it as its execution says: each node it must skip ends skipped with that cause, the rest succeed, and the run ends with `outcome`. The skipped nodes and their causes.
pub(crate) async fn finish_as_executed(
    store: &ControlStore,
    (claim, outcome): (&RunClaim, dagnet_server::runs::models::RunOutcome),
) -> std::collections::BTreeMap<String, String> {
    use crate::runs::main::execution::run_execution::run_execution;

    let execution = run_execution(
        store,
        (claim.request.run_id, claim.claim_id),
        StaleClaimTimeout::default(),
    )
    .await
    .expect("execution")
    .expect("claimed");
    let skipped = crate::runs::tests::helpers::core_skips(store, &execution).await;
    report(store, claim, RunChange::Started).await;
    for node in &claim.request.selection {
        let cause = skipped.get(node).cloned();
        let change = RunChange::NodeFinished {
            node_key: node.clone(),
            outcome: cause
                .as_ref()
                .map_or(NodeOutcome::Success, |_| NodeOutcome::Skipped),
            rows_affected: cause.is_none().then_some(1),
            table_rows: None,
            no_change_reason: None,
            error_code: None,
            skipped_because_of: cause,
            error_message: None,
            phase: None,
            action: None,
            warnings: Vec::new(),
            soft_skip: false,
        };
        report(store, claim, change).await;
    }
    report(
        store,
        claim,
        RunChange::Finished {
            outcome,
            reason: "worker finished".into(),
            reason_code: None,
            exit_code: None,
            help: None,
        },
    )
    .await;
    skipped
}

/// Claim the runs ready in the group's location now, up to four, by job.
pub(crate) async fn claim_ready(
    store: &ControlStore,
    group: &crate::runs::tests::test_types::MemberRetryGroup,
) -> std::collections::BTreeMap<String, RunClaim> {
    use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;

    let limits = std::collections::BTreeMap::new();
    let mut claimed = std::collections::BTreeMap::new();
    for _ in 0..4 {
        let claim = claim_next_run::<SqlRunHost>(
            store,
            &group.lease,
            &limits,
            Some((group.location_id, "development")),
        )
        .await
        .expect("claim");
        claimed
            .extend(claim.map(|claim| (claim.request.job_key.clone().unwrap_or_default(), claim)));
    }
    claimed
}

/// Fail the load the group run started with, advance the group, and claim what is ready then. The claims before the failure, with the load's, and those after it.
pub(crate) async fn fail_load(
    store: &ControlStore,
    group: &crate::runs::tests::test_types::MemberRetryGroup,
) -> (
    std::collections::BTreeMap<String, RunClaim>,
    std::collections::BTreeMap<String, RunClaim>,
) {
    use dagnet_server::runs::main::execution::advance_groups::advance_groups;
    use dagnet_server::runs::models::RunOutcome;

    use crate::runs::tests::claim_helpers::finish;

    let mut first = claim_ready(store, group).await;
    first.insert(
        group.staging.request.job_key.clone().unwrap_or_default(),
        group.staging.clone(),
    );
    finish(
        store,
        &first["loads_job"],
        (NodeOutcome::Failed, RunOutcome::Failed),
    )
    .await;
    advance_groups::<SqlRunHost>(
        store,
        &group.lease,
        (
            &std::collections::BTreeMap::new(),
            (group.location_id, "development"),
        ),
    )
    .await
    .expect("advance after the load fails");
    let after = claim_ready(store, group).await;
    (first, after)
}

/// A node the worker skipped because of `cause`.
pub(crate) fn skipped_because(node_key: &str, cause: &str) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome: NodeOutcome::Skipped,
        rows_affected: None,
        table_rows: None,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: Some(cause.into()),
        error_message: None,
        phase: None,
        action: None,
        warnings: Vec::new(),
        soft_skip: false,
    }
}

/// A person's cancel of `job_key` inside the group run, giving `reason`.
pub(crate) fn member_cancel(
    group: &MemberRetryGroup,
    (job_key, reason): (&str, &str),
) -> CancelMemberRequest {
    CancelMemberRequest {
        event_id: Uuid::now_v7(),
        job_group_run_id: group.group,
        job_key: job_key.into(),
        reason: reason.into(),
        force: false,
    }
}

/// The run record of member `job_key`'s first attempt in the group run.
pub(crate) async fn member(
    store: &ControlStore,
    group: &MemberRetryGroup,
    job_key: &str,
) -> RunRecord {
    run_record(store, group, Uuid::new_v5(&group.group, job_key.as_bytes())).await
}

/// Run `run_id`'s record, as the run listings read it.
pub(crate) async fn run_record(
    store: &ControlStore,
    group: &MemberRetryGroup,
    run_id: Uuid,
) -> RunRecord {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, family) = run_family_in::<SqlRunHost>(
        transaction,
        (group.location_id, "development"),
        (run_id, None),
    )
    .await
    .expect("family");
    commit(transaction).await.expect("commit");
    family
        .expect("run in its family")
        .runs
        .into_iter()
        .find(|record| record.run_id == run_id)
        .expect("run listed")
}

/// A run page's nodes: each run's, by node key.
pub(crate) type HeldNodes = BTreeMap<Uuid, BTreeMap<String, RunNodeRecord>>;

/// The nodes of `run_id` and its member runs changed since `since`, as a run page reads them.
pub(crate) async fn node_changes(
    store: &ControlStore,
    run_id: Uuid,
    since: Option<i64>,
) -> RunNodeChanges {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, (version, full, runs)) =
        node_changes_in::<SqlRunHost>(transaction, (run_id, since))
            .await
            .expect("node changes");
    commit(transaction).await.expect("commit");
    RunNodeChanges {
        version,
        full,
        runs,
    }
}

/// `held` with `answer` applied as a run page applies it: a full answer replaces everything, a whole run its nodes.
pub(crate) fn apply_node_changes(held: &mut HeldNodes, answer: &RunNodeChanges) {
    held.retain(|_, _| !answer.full);
    for run in &answer.runs {
        let nodes = held.entry(run.run_id).or_default();
        nodes.retain(|_, _| !run.whole);
        nodes.extend(
            run.nodes
                .iter()
                .map(|node| (node.node_key.clone(), node.clone())),
        );
    }
}

/// The family of `run_id` changed since `since`, as a run page reads it.
pub(crate) async fn run_family(
    store: &ControlStore,
    scope: (Uuid, &str),
    (run_id, since): (Uuid, Option<i64>),
) -> RunFamily {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, family) = run_family_in::<SqlRunHost>(transaction, scope, (run_id, since))
        .await
        .expect("family");
    commit(transaction).await.expect("commit");
    RunFamily::from(family.expect("run in its family"))
}

/// `held` with `answer` applied as a run page applies it: the runs it carries replace those held, and runs no longer in the family go.
pub(crate) fn apply_run_family(held: &mut BTreeMap<Uuid, RunRecord>, answer: &RunFamily) {
    held.retain(|run_id, _| !answer.full && answer.run_ids.contains(run_id));
    held.extend(answer.runs.iter().map(|run| (run.run_id, run.clone())));
}

/// Report `claim`'s run as started, each of `nodes` as it ended, then the run's `outcome`.
pub(crate) async fn report_member(
    store: &ControlStore,
    claim: &RunClaim,
    (nodes, outcome): (
        &[crate::runs::tests::test_types::ChainNode],
        dagnet_server::runs::models::RunOutcome,
    ),
) {
    use crate::runs::models::RunChange;

    report(store, claim, RunChange::Started).await;
    for (node, ended, cause, message) in nodes {
        let change = RunChange::NodeFinished {
            node_key: (*node).into(),
            outcome: *ended,
            rows_affected: None,
            table_rows: None,
            no_change_reason: None,
            error_code: None,
            skipped_because_of: cause.map(str::to_owned),
            error_message: message.map(str::to_owned),
            phase: None,
            action: None,
            warnings: Vec::new(),
            soft_skip: false,
        };
        report(store, claim, change).await;
    }
    let finished = RunChange::Finished {
        outcome,
        reason: "worker finished".into(),
        reason_code: None,
        exit_code: Some(0),
        help: None,
    };
    report(store, claim, finished).await;
}

/// The member retry group once a person retried staging_job whole `retries` times, each while the attempt before it ran; each stopped attempt reported every node cancelled, letting go of them, but did not end, and the last retry built all three and ended.
pub(crate) async fn retry_while_stopping(store: &ControlStore, retries: usize) -> MemberRetryGroup {
    let started = start_member_retry_group(
        store,
        (false, rerun_only(&["customers", "inventory", "products"])),
    )
    .await;
    let (limits, lease) = (BTreeMap::new(), &started.lease);
    let scope = (started.location_id, "development");
    let admin = (&started.context, started.people.0);
    let mut running: RunClaim = started.staging.clone();
    report(store, &running, RunChange::Started).await;
    for _ in 0..retries {
        let request = member_retry(&started, ("staging_job", RetryMemberScope::WholeJob));
        assert!(
            request_member_retry(store, admin, &request)
                .await
                .expect("retry the running member"),
            "the retry is queued while the attempt before it runs"
        );
        for node in running.request.selection.clone() {
            report(
                store,
                &running,
                node_finished(&node, NodeOutcome::Cancelled),
            )
            .await;
        }
        advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
            .await
            .expect("advance after the stopped attempt's last node");
        running = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
            .await
            .expect("claim the retry")
            .expect("ready once the stopped attempt let go of its nodes");
        assert_eq!(running.request.run_id, request.run_id);
        report(store, &running, RunChange::Started).await;
    }
    for node in running.request.selection.clone() {
        report(store, &running, node_finished(&node, NodeOutcome::Success)).await;
    }
    report(
        store,
        &running,
        RunChange::Finished {
            outcome: RunOutcome::Success,
            reason: "synthetic child completed".into(),
            reason_code: None,
            exit_code: Some(0),
            help: None,
        },
    )
    .await;
    advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
        .await
        .expect("advance after the last retry");
    started
}

/// The first attempt of [`retry_while_stopping`] ends cancelled.
pub(crate) async fn end_stopped_attempt(store: &ControlStore, started: &MemberRetryGroup) {
    report(
        store,
        &started.staging,
        RunChange::Finished {
            outcome: RunOutcome::Cancelled,
            reason: "cancelled".into(),
            reason_code: Some(RunReasonCode::Cancelled),
            exit_code: None,
            help: None,
        },
    )
    .await;
}

/// The status of the group run of `started`.
pub(crate) async fn group_status(store: &ControlStore, started: &MemberRetryGroup) -> RunStatus {
    list_runs(store, (started.location_id, "development"), 100)
        .await
        .expect("runs")
        .runs
        .into_iter()
        .find(|record| record.run_id == started.group)
        .expect("group listed")
        .status
}

/// The host a person's browser reaches the server at, which the API's password sign-in names as its origin.
pub(crate) const PERSON_HOST: &str = "control.example.com";

/// A person's `retry`, sent to the server's API at `api` as the web UI sends it, as `group`'s administrator, while the worker of `reporting` reports progress on `node_key` without pause, so the group keeps changing while the retry is planned: the answer's HTTP status, and whether the retry was new.
pub(crate) async fn retry_while_reporting(
    store: &ControlStore,
    (api, group): (&str, &MemberRetryGroup),
    (retry, (reporting, node_key)): (
        &dagnet_server::runs::models::RetryMemberRequest,
        (&RunClaim, &str),
    ),
) -> (u16, bool) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::api::constants::PASSWORD_CSRF_HEADER;

    report(store, reporting, RunChange::Started).await;
    report(
        store,
        reporting,
        RunChange::NodeStarted {
            node_key: node_key.to_owned(),
        },
    )
    .await;
    let stop = Arc::new(AtomicBool::new(false));
    let reporter = {
        let (store, claim, node_key, stop) = (
            store.clone(),
            reporting.clone(),
            node_key.to_owned(),
            stop.clone(),
        );
        tokio::spawn(async move {
            let mut rows_so_far: i64 = 0;
            for _ in 0_u64.. {
                let false = stop.load(Ordering::SeqCst) else {
                    break;
                };
                rows_so_far += 1;
                let progress = RunChange::NodeProgress {
                    node_key: node_key.clone(),
                    rows_so_far,
                };
                report(&store, &claim, progress).await;
            }
            rows_so_far
        })
    };
    let answer = reqwest::Client::new()
        .post(format!("{api}/api/control/runs/retry-member"))
        .header(reqwest::header::HOST, PERSON_HOST)
        .header(reqwest::header::ORIGIN, format!("https://{PERSON_HOST}"))
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Session {}", group.bearer),
        )
        .header(PASSWORD_CSRF_HEADER, "retry")
        .json(retry)
        .send()
        .await
        .expect("the server answers the retry");
    let status: u16 = answer.status().as_u16();
    let body: serde_json::Value = answer.json().await.unwrap_or_default();
    stop.store(true, Ordering::SeqCst);
    let reported: i64 = reporter.await.expect("join the reporting worker");
    assert!(
        reported > 1,
        "the running member reported progress while the retry was planned"
    );
    (status, body["applied"].as_bool().unwrap_or_default())
}

/// Whether the retry was new; replaying the same request returns false.
pub(crate) async fn request_member_retry(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<bool, ControlError> {
    let (transaction, created) = member_retry_in::<SqlRunHost>(store, credentials, request).await?;
    commit(transaction).await?;
    Ok(created)
}

/// Whether the cancel was new; replaying the same request returns false.
pub(crate) async fn request_member_cancel(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &CancelMemberRequest,
) -> Result<bool, ControlError> {
    write(store, |transaction| {
        cancel_member_in::<SqlRunHost>(transaction, credentials, request)
    })
    .await
}
