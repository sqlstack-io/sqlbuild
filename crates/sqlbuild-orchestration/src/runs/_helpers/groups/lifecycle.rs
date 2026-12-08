//! A virtual parent advances only from durable child evidence under the scheduler's fence.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use serde_json::Value;
use uuid::Uuid;

use crate::declarations::models::DependencyFailure;
use crate::runs::_helpers::groups::admission::{
    admission_limits, admitted, earlier_waiter_blocks, limit_waiters,
};
use crate::runs::_helpers::groups::context::load_group;
use crate::runs::_helpers::groups::member_failures::member_failures;
use crate::runs::_helpers::groups::selection::{failed_upstream, member_dependencies};
use crate::runs::_helpers::lifecycle::cancellations::cancellations;
use crate::runs::_helpers::lifecycle::claims::reserve_claims;
use crate::runs::_helpers::lifecycle::publish_change::publish_change;
use crate::runs::constants::UNFINISHED_NODE_STATUSES;
use crate::runs::main::execution::run_verdict::run_verdict;
use crate::runs::models::{
    ChangingRun, JobGroupContext, JobGroupMember, NodeOutcome, QueueCandidate, RunChange,
    RunChangeRequest, RunKind, RunNodeRecord, RunOutcome, RunReasonCode, RunRecord, RunStatus,
};
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use crate::store::errors::ControlError;
use crate::store::main::{decode_row::decode_row, query::query};
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// Callers have already checked leadership; the surrounding transaction fences the entire advance.
pub(crate) async fn group_change(
    transaction: ControlTransaction,
    (run_id, change): (Uuid, RunChange),
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT r.status, r.cancel_requested_at, r.node_counts_json, r.worker_instance FROM sqb_runs r WHERE r.run_id=$1",
        vec![Parameter::Id(run_id)]).await?;
    let state: ChangingRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let event_id = Uuid::new_v5(
        &run_id,
        &serde_json::to_vec(&change).map_err(|error| ControlError::Invalid(error.to_string()))?,
    );
    publish_change(
        transaction,
        (
            &RunChangeRequest {
                event_id,
                run_id,
                claim_id: state.worker_instance,
                change,
            },
            &state,
        ),
        origin,
    )
    .await
}

/// `origin` links the group's run failure, if advancing ends it failed.
pub(crate) async fn advance_group(
    transaction: ControlTransaction,
    (parent_id, origin): (Uuid, Option<&str>),
    limits: &BTreeMap<String, NonZeroU32>,
    eligible: Option<&BTreeSet<(Uuid, String)>>,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, group) = load_group(transaction, parent_id).await?;
    let parent = &group.parent;
    let children = &group.children;
    if parent.state.status.is_terminal() {
        return Ok(transaction);
    }
    if parent.state.cancel_requested_at.is_some() {
        let open = children
            .iter()
            .map(|child| (child.request_json.run_id, &child.state))
            .chain(
                group
                    .unreadable
                    .iter()
                    .map(|member| (member.run_id, &member.state)),
            );
        for (run_id, state) in open {
            if !state.status.is_terminal() && state.cancel_requested_at.is_none() {
                transaction = group_change(
                    transaction,
                    (
                        run_id,
                        RunChange::CancelRequested {
                            actor: "system:group".into(),
                            reason: "parent group cancellation requested".into(),
                        },
                    ),
                    origin,
                )
                .await?;
            }
        }
    } else if parent.state.status == RunStatus::Running {
        transaction = skip_blocked_members(transaction, &group, origin).await?;
    } else if parent.state.status == RunStatus::Queued && parent.request_json.due(transaction.now) {
        let admission = admitted(
            &parent.request_json,
            children.iter().map(|child| &child.request_json),
        );
        let files;
        (transaction, files) = snapshot_database_files(
            transaction,
            &BTreeSet::from([parent.request_json.snapshot_id]),
        )
        .await?;
        let file: Option<&str> = files
            .get(&parent.request_json.snapshot_id)
            .map(String::as_str);
        let wanted = admission_limits(
            &parent.request_json,
            children.iter().map(|child| &child.request_json),
            file,
        );
        let waiters;
        (transaction, waiters) = limit_waiters(transaction, eligible).await?;
        let candidate = QueueCandidate {
            request_json: parent.request_json.clone(),
            queued_at: parent.queued_at,
        };
        if earlier_waiter_blocks(&waiters, &candidate, &wanted) {
            return Ok(transaction);
        }
        (transaction, _) = query(transaction, "SAVEPOINT group_claim", vec![]).await?;
        let reserved;
        (transaction, reserved) = reserve_claims(transaction, &admission, limits, file).await?;
        if !reserved {
            (transaction, _) =
                query(transaction, "ROLLBACK TO SAVEPOINT group_claim", vec![]).await?;
        } else {
            transaction =
                group_change(transaction, (parent_id, RunChange::Started), origin).await?;
        }
        (transaction, _) = query(transaction, "RELEASE SAVEPOINT group_claim", vec![]).await?;
    }
    if group.members().next().is_some() && group.members().all(|member| member.status.is_terminal())
    {
        transaction = finish_group(transaction, &group, origin).await?;
    }
    Ok(transaction)
}

/// End each queued member whose policy is `skip` once a job it depends on ended without success, naming who cancelled that job when someone did.
async fn skip_blocked_members(
    mut transaction: ControlTransaction,
    group: &JobGroupContext,
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let Some(declaration) = group
        .parent
        .request_json
        .job_key
        .as_ref()
        .and_then(|name| group.definitions.groups.get(name))
    else {
        return Ok(transaction);
    };
    for child in &group.children {
        let request = &child.request_json;
        let Some(name) = request.job_key.as_deref() else {
            continue;
        };
        if child.state.status != RunStatus::Queued
            || child.state.cancel_requested_at.is_some()
            || declaration.member_dependency_failure(name) != DependencyFailure::Skip
        {
            continue;
        }
        let Some(failed) = failed_upstream(group, &member_dependencies(group, name)) else {
            continue;
        };
        let failed_job = failed.job_key;
        let cancellation;
        (transaction, cancellation) = cancellations(transaction, &[failed.run_id]).await?;
        let reason = match cancellation.get(&failed.run_id) {
            Some(cancel) if failed.status == RunStatus::Cancelled => {
                format!("skipped because {failed_job} was {}", cancel.by())
            }
            _ => format!("skipped because {failed_job} did not succeed"),
        };
        let order = transaction.byte_order("n.node_key");
        let rows;
        (transaction, rows) = query(transaction,
            &format!("SELECT n.node_key, n.skipped_because_of FROM sqb_run_nodes n WHERE n.run_id=$1 AND n.kind='node' \
             AND n.status IN ({UNFINISHED_NODE_STATUSES}) ORDER BY CASE n.status WHEN 'failed' THEN 0 ELSE 1 END, {order} LIMIT 1"),
            vec![Parameter::Id(failed.run_id)]).await?;
        let cause: Option<String> = rows.first().and_then(|row| {
            row["skipped_because_of"]
                .as_str()
                .or_else(|| row["node_key"].as_str())
                .map(str::to_owned)
        });
        for node_key in &request.selection {
            transaction = group_change(
                transaction,
                (
                    request.run_id,
                    RunChange::NodeFinished {
                        node_key: node_key.clone(),
                        outcome: NodeOutcome::Skipped,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: cause.clone(),
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                    },
                ),
                origin,
            )
            .await?;
        }
        transaction = group_change(
            transaction,
            (
                request.run_id,
                RunChange::Finished {
                    outcome: RunOutcome::Skipped,
                    reason,
                    reason_code: Some(RunReasonCode::UpstreamNotSucceeded),
                    exit_code: None,
                },
            ),
            origin,
        )
        .await?;
    }
    Ok(transaction)
}

/// A failed member fails the group, as does a cancelled one that failed earlier in the group run; otherwise a cancelled member, and what it held back, ends it cancelled, naming each cancel and who asked.
async fn finish_group(
    transaction: ControlTransaction,
    group: &JobGroupContext,
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let parent = &group.parent;
    let parent_id = parent.request_json.run_id;
    let (mut transaction, mut groups) = group_node_rows(transaction, &[parent_id]).await?;
    let nodes: BTreeMap<String, (RunNodeRecord, bool)> =
        groups.remove(&parent_id).unwrap_or_default();
    let mut outcomes: BTreeSet<String> = BTreeSet::new();
    let mut facts: BTreeMap<String, (NodeOutcome, Option<String>)> = BTreeMap::new();
    let mut failures;
    (transaction, failures) = member_failures(transaction, parent_id).await?;
    for key in &parent.request_json.selection {
        let node = nodes
            .get(key)
            .and_then(|(node, ran)| ran.then_some(node))
            .ok_or_else(|| ControlError::Invalid("group node has no child evidence".into()))?;
        outcomes.insert(node.status.clone());
        let outcome: NodeOutcome = serde_json::from_value(serde_json::json!(node.status))
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        facts.insert(key.clone(), (outcome, node.skipped_because_of.clone()));
        let (error_message, phase) = if outcome == NodeOutcome::Failed {
            failures.remove(key).unwrap_or_default()
        } else {
            (None, None)
        };
        transaction = group_change(
            transaction,
            (
                parent_id,
                RunChange::NodeFinished {
                    node_key: key.clone(),
                    outcome,
                    rows_affected: node.rows_affected,
                    table_rows: node.table_rows,
                    no_change_reason: node.no_change_reason.clone(),
                    error_code: node.error_code.clone(),
                    skipped_because_of: node.skipped_because_of.clone(),
                    error_message,
                    phase,
                    action: None,
                    warnings: Vec::new(),
                },
            ),
            origin,
        )
        .await?;
    }
    let bad = group
        .members()
        .any(|member| !matches!(member.status, RunStatus::Success | RunStatus::Warn))
        || run_verdict(&facts).0 == RunOutcome::Failed;
    let cancelled: Vec<JobGroupMember<'_>> = group
        .members()
        .filter(|member| member.status == RunStatus::Cancelled)
        .collect();
    let failed = group.members().any(|member| {
        !matches!(
            member.status,
            RunStatus::Success
                | RunStatus::Warn
                | RunStatus::Cancelled
                | RunStatus::Skipped
                | RunStatus::Blocked
        )
    }) || outcomes.contains("failed");
    let earlier_failure;
    (transaction, earlier_failure) =
        failed_before_cancel(transaction, (parent_id, &cancelled)).await?;
    let failed = failed || earlier_failure;
    let mut reason = "all group children have durable terminal outcomes".to_owned();
    let outcome = if parent.state.cancel_requested_at.is_some() {
        RunOutcome::Cancelled
    } else if bad && (failed || cancelled.is_empty()) {
        RunOutcome::Failed
    } else if bad {
        let ids: Vec<Uuid> = cancelled.iter().map(|member| member.run_id).collect();
        let found;
        (transaction, found) = cancellations(transaction, &ids).await?;
        reason = cancelled
            .iter()
            .map(|member| {
                let job = member.job_key;
                found.get(&member.run_id).map_or_else(
                    || format!("{job} cancelled"),
                    |cancel| format!("{job} {}", cancel.by()),
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        RunOutcome::Cancelled
    } else if outcomes.contains("warn")
        || group
            .members()
            .any(|member| member.status == RunStatus::Warn)
    {
        RunOutcome::Warn
    } else {
        RunOutcome::Success
    };
    let ignored: i64 = group
        .children
        .iter()
        .map(|child| child.state.ignored_audit_failures)
        .chain(
            group
                .unreadable
                .iter()
                .map(|member| member.state.ignored_audit_failures),
        )
        .sum();
    let mut transaction = transaction;
    if ignored > 0 {
        transaction = group_change(
            transaction,
            (
                parent_id,
                RunChange::AuditFailuresIgnored {
                    count: u32::try_from(ignored).unwrap_or(u32::MAX),
                },
            ),
            origin,
        )
        .await?;
    }
    group_change(
        transaction,
        (
            parent_id,
            RunChange::Finished {
                outcome,
                reason,
                reason_code: match outcome {
                    RunOutcome::Failed => Some(RunReasonCode::MemberFailed),
                    RunOutcome::Cancelled => Some(RunReasonCode::Cancelled),
                    _ => None,
                },
                exit_code: None,
            },
        ),
        origin,
    )
    .await
}

/// Whether a member that ended cancelled was cancelled after a failure it never recovered from: following its earlier attempts back past cancelled ones, such as a failure whose retry was then cancelled, the first that ran to an end failed. That failure still fails the group.
async fn failed_before_cancel(
    transaction: ControlTransaction,
    (parent_id, cancelled): (Uuid, &[JobGroupMember<'_>]),
) -> Result<(ControlTransaction, bool), ControlError> {
    if cancelled.is_empty() {
        return Ok((transaction, false));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id, rerun_of_run_id, status FROM sqb_runs WHERE parent_run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let mut attempts: BTreeMap<Uuid, (Option<Uuid>, RunStatus)> = BTreeMap::new();
    for row in &rows {
        let earlier: Option<Uuid> = serde_json::from_value(row["rerun_of_run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let status: RunStatus = serde_json::from_value(row["status"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        attempts.insert(stored_id(&row["run_id"])?, (earlier, status));
    }
    let failed = cancelled.iter().any(|member| {
        let mut earlier = attempts
            .remove(&member.run_id)
            .and_then(|(before, _)| before);
        while let Some((before, status)) = earlier.and_then(|run_id| attempts.remove(&run_id)) {
            if status != RunStatus::Cancelled {
                return status == RunStatus::Failed;
            }
            earlier = before;
        }
        false
    });
    Ok((transaction, failed))
}

/// Each member node's record from the member's latest attempt that ran it, keyed by the member's first attempt in the group run and the node.
pub(crate) async fn latest_member_nodes(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<(Uuid, String), RunNodeRecord>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT n.*, r.rerun_of_run_id AS previous_attempt FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
         WHERE r.parent_run_id=$1 AND n.kind='node' ORDER BY r.run_id, n.node_key",
        vec![Parameter::Id(parent_id)]).await?;
    Ok((transaction, latest_attempts(rows)?))
}

/// Each of these group runs' own nodes as its members ran them, in one read whatever their number: each node's record from the member whose latest attempt went worst with it (failed, cancelled, skipped or not run, warned, succeeded, then running), and whether a member ran it at all; a node no member reached keeps the group's own row. `finish_group` stores these rows, and the group's counts while it runs are these rows counted, so the two never disagree.
async fn group_node_rows(
    transaction: ControlTransaction,
    parent_ids: &[Uuid],
) -> Result<
    (
        ControlTransaction,
        BTreeMap<Uuid, BTreeMap<String, (RunNodeRecord, bool)>>,
    ),
    ControlError,
> {
    let placeholders: Vec<String> = (1..=parent_ids.len())
        .map(|index| format!("${index}"))
        .collect();
    let placeholders = placeholders.join(", ");
    let (transaction, rows) = query(transaction, &format!(
        "SELECT n.*, r.rerun_of_run_id AS previous_attempt, COALESCE(r.parent_run_id, r.run_id) AS group_run_id \
         FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
         WHERE (r.parent_run_id IN ({placeholders}) OR r.run_id IN ({placeholders})) AND n.kind='node' ORDER BY r.run_id, n.node_key"),
        parent_ids.iter().copied().map(Parameter::Id).collect()).await?;
    let mut own: BTreeMap<Uuid, Vec<RunNodeRecord>> = BTreeMap::new();
    let mut members: BTreeMap<Uuid, Vec<Row>> = BTreeMap::new();
    for row in rows {
        let group_id = stored_id(&row["group_run_id"])?;
        if stored_id(&row["run_id"])? == group_id {
            own.entry(group_id).or_default().push(decode_row(row)?);
        } else {
            members.entry(group_id).or_default().push(row);
        }
    }
    let rank = |status: &str| match status {
        "failed" => 6,
        "cancelled" => 5,
        "skipped" | "not_run" => 4,
        "warn" => 3,
        "success" => 2,
        "running" => 1,
        _ => 0,
    };
    let mut groups: BTreeMap<Uuid, BTreeMap<String, (RunNodeRecord, bool)>> = BTreeMap::new();
    for (group_id, own) in own {
        let mut ran: BTreeMap<String, RunNodeRecord> = BTreeMap::new();
        for node in latest_attempts(members.remove(&group_id).unwrap_or_default())?.into_values() {
            if ran
                .get(&node.node_key)
                .is_none_or(|previous| rank(&node.status) > rank(&previous.status))
            {
                ran.insert(node.node_key.clone(), node);
            }
        }
        let nodes: BTreeMap<String, (RunNodeRecord, bool)> = own
            .into_iter()
            .map(|node| match ran.remove(&node.node_key) {
                Some(member) => (node.node_key, (member, true)),
                None => (node.node_key.clone(), (node, false)),
            })
            .collect();
        groups.insert(group_id, nodes);
    }
    Ok((transaction, groups))
}

/// Each started group's node counts as `finish_group` will store them, in one statement for every started group listed.
pub(crate) async fn live_group_counts(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let started: Vec<Uuid> = runs
        .iter()
        .filter(|run| {
            run.kind == RunKind::JobGroup
                && run.status != RunStatus::Queued
                && !run.status.is_terminal()
        })
        .map(|run| run.run_id)
        .collect();
    if started.is_empty() {
        return Ok(transaction);
    }
    let (transaction, mut groups) = group_node_rows(transaction, &started).await?;
    for run in runs.iter_mut() {
        let Some(nodes) = groups.remove(&run.run_id) else {
            continue;
        };
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for (node, _) in nodes.values() {
            *counts.entry(node.status.clone()).or_default() += 1;
        }
        run.node_counts_json = counts;
    }
    Ok(transaction)
}

/// Each node's record from its member's latest attempt, keyed by the member's first attempt in the group run and the node.
fn latest_attempts(
    rows: Vec<Row>,
) -> Result<BTreeMap<(Uuid, String), RunNodeRecord>, ControlError> {
    let mut latest: BTreeMap<(Uuid, String), (usize, RunNodeRecord)> = BTreeMap::new();
    let previous: BTreeMap<Uuid, Uuid> = rows
        .iter()
        .map(previous_attempt)
        .filter_map(Result::transpose)
        .collect::<Result<_, ControlError>>()?;
    let runs: BTreeSet<Uuid> = rows
        .iter()
        .map(|row| stored_id(&row["run_id"]))
        .collect::<Result<_, ControlError>>()?;
    for row in rows {
        let (mut first, mut attempt) = (stored_id(&row["run_id"])?, 1);
        while let Some(earlier) = previous
            .get(&first)
            .filter(|earlier| runs.contains(*earlier))
        {
            (first, attempt) = (*earlier, attempt + 1);
        }
        let node: RunNodeRecord = decode_row(row)?;
        let key = (first, node.node_key.clone());
        if latest.get(&key).is_none_or(|(seen, _)| attempt > *seen) {
            latest.insert(key, (attempt, node));
        }
    }
    Ok(latest
        .into_iter()
        .map(|(key, (_, node))| (key, node))
        .collect())
}

/// A stored run ID column.
fn stored_id(value: &Value) -> Result<Uuid, ControlError> {
    serde_json::from_value(value.clone()).map_err(|error| ControlError::Invalid(error.to_string()))
}

/// A member run and the earlier attempt it reruns, when it reruns one.
fn previous_attempt(row: &Row) -> Result<Option<(Uuid, Uuid)>, ControlError> {
    if row["previous_attempt"].is_null() {
        return Ok(None);
    }
    Ok(Some((
        stored_id(&row["run_id"])?,
        stored_id(&row["previous_attempt"])?,
    )))
}
