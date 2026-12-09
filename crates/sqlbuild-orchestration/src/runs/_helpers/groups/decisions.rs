//! What a group run does next, decided from its loaded members and node facts alone; `lifecycle` reads the facts and applies each decision with SQL.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::declarations::models::DependencyFailure;
use crate::runs::_helpers::groups::selection::{failed_upstream, member_dependencies};
use crate::runs::_helpers::lifecycle::cancellations::Cancellation;
use crate::runs::main::execution::run_verdict::run_verdict;
use crate::runs::models::{
    JobGroupContext, JobGroupMember, NodeOutcome, RunChange, RunNodeRecord, RunOutcome,
    RunReasonCode, RunStatus,
};
use crate::runs::types::{GroupNodeFacts, GroupVerdict, MemberSkip, NodeFailure};
use crate::store::errors::ControlError;

/// Each member a group cancel has yet to stop: not ended, and not already asked to cancel.
pub(crate) fn members_to_cancel(group: &JobGroupContext) -> Vec<Uuid> {
    group
        .children
        .iter()
        .map(|child| (child.request_json.run_id, &child.state))
        .chain(
            group
                .unreadable
                .iter()
                .map(|member| (member.run_id, &member.state)),
        )
        .filter(|(_, state)| !state.status.is_terminal() && state.cancel_requested_at.is_none())
        .map(|(run_id, _)| run_id)
        .collect()
}

/// Each queued member whose policy is `skip` and a job it depends on ended without success, with that job.
pub(crate) fn members_to_skip(group: &JobGroupContext) -> Vec<MemberSkip<'_>> {
    let Some(declaration) = group
        .parent
        .request_json
        .job_key
        .as_ref()
        .and_then(|name| group.definitions.groups.get(name))
    else {
        return Vec::new();
    };
    group
        .children
        .iter()
        .filter_map(|child| {
            let request = &child.request_json;
            let name = request.job_key.as_deref()?;
            let skips = child.state.status == RunStatus::Queued
                && child.state.cancel_requested_at.is_none()
                && declaration.member_dependency_failure(name) == DependencyFailure::Skip;
            let upstream = skips
                .then(|| failed_upstream(group, &member_dependencies(group, name)))
                .flatten()?;
            Some((request, upstream))
        })
        .collect()
}

/// Why a skipped member ended: who cancelled the job it depends on, when someone did, or that the job did not succeed.
pub(crate) fn skip_reason(
    upstream: &JobGroupMember<'_>,
    cancellation: Option<&Cancellation>,
) -> String {
    let job = upstream.job_key;
    match cancellation {
        Some(cancel) if upstream.status == RunStatus::Cancelled => {
            format!("skipped because {job} was {}", cancel.by())
        }
        _ => format!("skipped because {job} did not succeed"),
    }
}

/// Whether every member has ended, so the group run ends too.
pub(crate) fn group_settled(group: &JobGroupContext) -> bool {
    group.members().next().is_some() && group.members().all(|member| member.status.is_terminal())
}

/// The group's own node results as its members left them, in the group's selection order, with each failed node's error: the node changes to store, the statuses seen, and each node's outcome and cause for the run verdict.
pub(crate) fn group_node_results(
    selection: &BTreeSet<String>,
    nodes: &BTreeMap<String, (RunNodeRecord, bool)>,
    mut failures: BTreeMap<String, NodeFailure>,
) -> Result<(Vec<RunChange>, BTreeSet<String>, GroupNodeFacts), ControlError> {
    let mut changes: Vec<RunChange> = Vec::new();
    let mut outcomes: BTreeSet<String> = BTreeSet::new();
    let mut facts = GroupNodeFacts::new();
    for key in selection {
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
        changes.push(RunChange::NodeFinished {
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
        });
    }
    Ok((changes, outcomes, facts))
}

/// The members that ended cancelled.
pub(crate) fn cancelled_members(group: &JobGroupContext) -> Vec<JobGroupMember<'_>> {
    group
        .members()
        .filter(|member| member.status == RunStatus::Cancelled)
        .collect()
}

/// How a settled group ends. A cancel of the group ends it cancelled; a failed member fails it, as does a cancelled one that failed earlier in the group run (`earlier_failure`); otherwise a cancelled member, and what it held back, ends it cancelled; then a warning warns it.
pub(crate) fn group_verdict<'a>(
    group: &'a JobGroupContext,
    (outcomes, facts): (&BTreeSet<String>, &GroupNodeFacts),
    earlier_failure: bool,
) -> GroupVerdict<'a> {
    let bad = group
        .members()
        .any(|member| !matches!(member.status, RunStatus::Success | RunStatus::Warn))
        || run_verdict(facts, &BTreeMap::new()).0 == RunOutcome::Failed;
    let cancelled = cancelled_members(group);
    let failed = group.members().any(|member| {
        !matches!(
            member.status,
            RunStatus::Success
                | RunStatus::Warn
                | RunStatus::Cancelled
                | RunStatus::Skipped
                | RunStatus::Blocked
        )
    }) || outcomes.contains("failed")
        || earlier_failure;
    if group.parent.state.cancel_requested_at.is_some() {
        GroupVerdict::Cancelled
    } else if bad && (failed || cancelled.is_empty()) {
        GroupVerdict::Failed
    } else if bad {
        GroupVerdict::MembersCancelled(cancelled)
    } else if outcomes.contains("warn")
        || group
            .members()
            .any(|member| member.status == RunStatus::Warn)
    {
        GroupVerdict::Warn
    } else {
        GroupVerdict::Success
    }
}

/// A group ended by cancelled members names each cancel and who asked, from the cancel requests `found`.
pub(crate) fn members_cancelled_reason(
    cancelled: &[JobGroupMember<'_>],
    found: &BTreeMap<Uuid, Cancellation>,
) -> String {
    cancelled
        .iter()
        .map(|member| {
            let job = member.job_key;
            found.get(&member.run_id).map_or_else(
                || format!("{job} cancelled"),
                |cancel| format!("{job} {}", cancel.by()),
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The audit failures the group's members ignored between them, when there were any.
pub(crate) fn ignored_audit_failures(group: &JobGroupContext) -> Option<u32> {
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
    (ignored > 0).then(|| u32::try_from(ignored).unwrap_or(u32::MAX))
}

/// The change that ends the group run with its verdict's outcome and `reason`.
pub(crate) fn group_finished(verdict: &GroupVerdict<'_>, reason: String) -> RunChange {
    let (outcome, reason_code) = match verdict {
        GroupVerdict::Failed => (RunOutcome::Failed, Some(RunReasonCode::MemberFailed)),
        GroupVerdict::Cancelled | GroupVerdict::MembersCancelled(_) => {
            (RunOutcome::Cancelled, Some(RunReasonCode::Cancelled))
        }
        GroupVerdict::Warn => (RunOutcome::Warn, None),
        GroupVerdict::Success => (RunOutcome::Success, None),
    };
    RunChange::Finished {
        outcome,
        reason,
        reason_code,
        exit_code: None,
    }
}
