//! What a group run does next, decided from its loaded members and node facts alone; `lifecycle` reads the facts and applies each decision with SQL.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::declarations::models::DependencyFailure;
use crate::group_outcomes::models::EndedNode;
use crate::group_outcomes::models::{
    HeldBackKind, UpstreamNodeOutcome, UpstreamOutcome, UpstreamRoot,
};
use crate::runs::_helpers::groups::selection::{failed_upstream, member_dependencies};
use crate::runs::_helpers::lifecycle::cancellations::Cancellation;
use crate::runs::constants::AUDIT_KEY_PREFIX;
use crate::runs::constants::MEMBER_CHANGES_PER_TURN;
use crate::runs::main::execution::run_verdict::run_verdict;
use crate::runs::models::{
    JobGroupContext, JobGroupMember, NodeOutcome, RunChange, RunNodeRecord, RunOutcome,
    RunReasonCode, RunRequest, RunStatus,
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
            soft_skip: false,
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
pub(crate) fn group_verdict(
    group: &JobGroupContext,
    (outcomes, facts): (&BTreeSet<String>, &GroupNodeFacts),
    earlier_failure: bool,
) -> GroupVerdict {
    let bad = group
        .members()
        .any(|member| !matches!(member.status, RunStatus::Success | RunStatus::Warn))
        || run_verdict(facts, &BTreeSet::new()).0 == RunOutcome::Failed;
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
        GroupVerdict::MembersCancelled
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
pub(crate) fn group_finished(verdict: &GroupVerdict, reason: String) -> RunChange {
    let (outcome, reason_code) = match verdict {
        GroupVerdict::Failed => (RunOutcome::Failed, Some(RunReasonCode::MemberFailed)),
        GroupVerdict::Cancelled | GroupVerdict::MembersCancelled => {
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

/// Whether the node key names a load, whose relation the member's build may find missing, so a kept load is its own root.
fn is_load(key: &str) -> bool {
    key.starts_with("source:") || key.starts_with("load:")
}

/// What a member's build is told of its upstream members' nodes, `ended` being every node of their latest ended attempts: each node's outcome as one build records it (a soft skip keeps a node's output, and the member's build reading a source decides whether that source's relation still stands; a kept node names the root its skip started from, as one build names it, but a kept load names itself) and, for one that did not succeed, the node its skip started from, with that node's job and whether it failed. A root counts as skipped on purpose when its build skipped it, as one build reads the root itself whatever else its member did, or when a member that succeeded left it unrun; a failure, a cancel, a node left unrun by a member that did not succeed, or a root no upstream member recorded counts as failed. Under the `run` policy (`runs_regardless`) a failure counts only from a member a person cancelled, so the nodes behind other failures are left out and their readers run on what stands. Failures come first, so a reader of both a failure and a skip made on purpose is held back by the failure. Empty when every node succeeded.
pub(crate) fn upstream_seeds(ended: &[EndedNode], runs_regardless: bool) -> Vec<UpstreamOutcome> {
    let succeeded = |node: &EndedNode| matches!(node.status.as_str(), "success" | "warn");
    if ended.iter().all(succeeded) {
        return Vec::new();
    }
    let by_key: BTreeMap<&str, &EndedNode> =
        ended.iter().map(|node| (node.key.as_str(), node)).collect();
    let mut seeds: Vec<UpstreamOutcome> = ended
        .iter()
        .filter_map(|node| upstream_seed(node, &by_key, runs_regardless))
        .collect();
    seeds.sort_by_key(|seed| {
        seed.root
            .as_ref()
            .is_none_or(|root| root.kind != HeldBackKind::Failure)
    });
    seeds
}

/// What a member's build is told of `node`, one of `upstream_seeds`' nodes, whose roots `by_key` finds; none when it is left out.
fn upstream_seed(
    node: &EndedNode,
    by_key: &BTreeMap<&str, &EndedNode>,
    runs_regardless: bool,
) -> Option<UpstreamOutcome> {
    let outcome = match node.status.as_str() {
        "success" | "warn" => {
            return Some(UpstreamOutcome {
                node_key: node.key.clone(),
                outcome: UpstreamNodeOutcome::Succeeded,
                root: None,
            });
        }
        "failed" => UpstreamNodeOutcome::Failed,
        "skipped" if node.soft_skip => UpstreamNodeOutcome::Kept,
        _ => UpstreamNodeOutcome::NotRun,
    };
    let own_root: bool = match outcome {
        UpstreamNodeOutcome::Kept => is_load(&node.key),
        _ => outcome == UpstreamNodeOutcome::Failed,
    };
    let root_key: &str = node
        .skipped_because_of
        .as_deref()
        .filter(|_| !own_root)
        .unwrap_or(&node.key);
    let found: Option<&EndedNode> = by_key.get(root_key).copied();
    let root: &EndedNode = found.unwrap_or(node);
    let on_purpose = match root.status.as_str() {
        "skipped" => found.is_some(),
        "not_run" => matches!(root.member, RunStatus::Success | RunStatus::Warn),
        _ => false,
    };
    if !on_purpose && runs_regardless && root.member != RunStatus::Cancelled {
        return None;
    }
    Some(UpstreamOutcome {
        node_key: node.key.clone(),
        outcome,
        root: Some(UpstreamRoot {
            node_key: root_key.to_owned(),
            job_key: root.job.clone(),
            kind: if on_purpose {
                HeldBackKind::Skipped
            } else {
                HeldBackKind::Failure
            },
        }),
    })
}

/// What a group run does next at its loaded state: nothing once it ended; cancel its members while a cancel is asked; skip blocked members while it runs; start once queued and due. A step cancels or skips at most `MEMBER_CHANGES_PER_TURN` members, and `more` says others are left for another turn.
pub(crate) enum GroupStep<'a> {
    Ended,
    Cancel {
        members: Vec<Uuid>,
        more: bool,
    },
    Skip {
        members: Vec<MemberSkip<'a>>,
        more: bool,
    },
    Start,
    Wait,
}

/// The group's next step at `now`; whether it then ends is `group_settled`.
pub(crate) fn group_step(group: &JobGroupContext, now: DateTime<Utc>) -> GroupStep<'_> {
    let parent = &group.parent;
    if parent.state.status.is_terminal() {
        GroupStep::Ended
    } else if parent.state.cancel_requested_at.is_some() {
        let (members, more) = one_turn(members_to_cancel(group));
        GroupStep::Cancel { members, more }
    } else if parent.state.status == RunStatus::Running {
        let (members, more) = one_turn(members_to_skip(group));
        GroupStep::Skip { members, more }
    } else if parent.state.status == RunStatus::Queued && parent.request_json.due(now) {
        GroupStep::Start
    } else {
        GroupStep::Wait
    }
}

/// The first `MEMBER_CHANGES_PER_TURN` of `members`, and whether any are left past them.
fn one_turn<T>(mut members: Vec<T>) -> (Vec<T>, bool) {
    let more = members.len() > MEMBER_CHANGES_PER_TURN;
    members.truncate(MEMBER_CHANGES_PER_TURN);
    (members, more)
}

/// A blocked member's end: each of its nodes skipped because of `cause`, then the member skipped for `reason`; a failed audit it was to rerun alone has no node row to skip.
pub(crate) fn member_skipped(
    request: &RunRequest,
    cause: Option<&str>,
    reason: String,
) -> (Vec<RunChange>, RunChange) {
    let nodes: Vec<RunChange> = request
        .selection
        .iter()
        .filter(|key| !key.starts_with(AUDIT_KEY_PREFIX))
        .map(|node_key| RunChange::NodeFinished {
            node_key: node_key.clone(),
            outcome: NodeOutcome::Skipped,
            rows_affected: None,
            table_rows: None,
            no_change_reason: None,
            error_code: None,
            skipped_because_of: cause.map(str::to_owned),
            error_message: None,
            phase: None,
            action: None,
            warnings: Vec::new(),
            soft_skip: false,
        })
        .collect();
    let finished = RunChange::Finished {
        outcome: RunOutcome::Skipped,
        reason,
        reason_code: Some(RunReasonCode::UpstreamNotSucceeded),
        exit_code: None,
    };
    (nodes, finished)
}

/// Whether a `cancelled` member was cancelled after a failure it never recovered from: following each one's earlier `attempts` (its earlier attempt and status, by run) back past cancelled ones, the first that ran to an end failed.
pub(crate) fn cancelled_after_failure(
    mut attempts: BTreeMap<Uuid, (Option<Uuid>, RunStatus)>,
    cancelled: &[JobGroupMember<'_>],
) -> bool {
    cancelled.iter().any(|member| {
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
    })
}

/// A group's `own` nodes as its members ran them: each node's record from the member whose `latest` attempt went worst with it (failed, cancelled, skipped or not run, warned, succeeded, then running), and whether a member ran it at all; a node no member reached keeps the group's own record.
pub(crate) fn member_node_rows(
    own: Vec<RunNodeRecord>,
    latest: impl IntoIterator<Item = RunNodeRecord>,
) -> BTreeMap<String, (RunNodeRecord, bool)> {
    let rank = |status: &str| match status {
        "failed" => 6,
        "cancelled" => 5,
        "skipped" | "not_run" => 4,
        "warn" => 3,
        "success" => 2,
        "running" => 1,
        _ => 0,
    };
    let mut ran: BTreeMap<String, RunNodeRecord> = BTreeMap::new();
    for node in latest {
        if ran
            .get(&node.node_key)
            .is_none_or(|previous| rank(&node.status) > rank(&previous.status))
        {
            ran.insert(node.node_key.clone(), node);
        }
    }
    own.into_iter()
        .map(|node| match ran.remove(&node.node_key) {
            Some(member) => (node.node_key, (member, true)),
            None => (node.node_key.clone(), (node, false)),
        })
        .collect()
}
