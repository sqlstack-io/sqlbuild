//! Why a group run ended as it did, from its members' latest attempts: the one line its run record, alerts and Recall carry.

use crate::run_core::runs::models::JobGroupContext;
use crate::run_core::runs::types::{ListedNodeFields, RunHost, RunRequestFields};
use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::run_core::group_outcomes::models::GroupReason;
use crate::run_core::runs::_helpers::lifecycle::error_text::finished_failure;
use crate::run_core::runs::constants::SUPERSEDED_CHILD;
use crate::run_core::runs::types::GroupVerdict;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::liveness::cancellations::cancellations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// How many members or nodes each part of the reason names before it counts the rest.
const NAMED_PER_PART: usize = 3;
/// How much of a failed node's message the reason keeps.
const MESSAGE_CHARS: usize = 120;

/// The reason group run `group` ends with `verdict`, given its own node rows `nodes`: what failed, who cancelled, what that skipped or blocked, which members succeeded on a later attempt, what was skipped on purpose, which members select nothing on its target, and its warnings.
pub(crate) async fn group_reason<H: RunHost>(
    transaction: ControlTransaction,
    (group, verdict): (&JobGroupContext<H>, &GroupVerdict),
    nodes: &BTreeMap<String, (H::NodeRecord, bool)>,
) -> Result<(ControlTransaction, String), ControlError> {
    let parent_id = group.parent.request_json.run_id();
    let (transaction, members) = query(
        transaction,
        &format!(
            "SELECT r.job_key, r.status_reason FROM {{prefix}}runs r \
             WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD}"
        ),
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let said: BTreeMap<&str, &str> = members
        .iter()
        .filter_map(|row| Some((row["job_key"].as_str()?, row["status_reason"].as_str()?)))
        .collect();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.job_key, n.node_key, n.status, n.error_code, e.payload \
             FROM {{prefix}}run_nodes n JOIN {{prefix}}runs r ON r.run_id=n.run_id \
             LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
             WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} AND n.kind='node' \
             AND (n.status='failed' OR (r.status IN ('success', 'warn') \
             AND n.status IN ('skipped', 'not_run') \
             AND (n.skipped_because_of IS NULL OR n.skipped_because_of=n.node_key))) \
             ORDER BY r.job_key, n.node_key"
        ),
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let mut failed_nodes: BTreeMap<&str, String> = BTreeMap::new();
    let mut reason = GroupReason::default();
    for row in &rows {
        let (Some(job), Some(key)) = (row["job_key"].as_str(), row["node_key"].as_str()) else {
            continue;
        };
        let message: Option<String> = match finished_failure::<H::Change>(&row["payload"]) {
            Ok((Some(message), _)) => first_line(&message),
            Ok((None, _)) | Err(_) => None,
        };
        if row["status"].as_str() == Some("failed") {
            let code = row["error_code"].as_str();
            failed_nodes
                .entry(job)
                .or_insert_with(|| match (code, message) {
                    (Some(code), Some(message)) => format!("{key} {code}: {message}"),
                    (Some(code), None) => format!("{key} {code}"),
                    (None, Some(message)) => format!("{key}: {message}"),
                    (None, None) => format!("{key} failed"),
                });
        } else {
            reason.intended.push((key.to_owned(), message));
        }
    }
    reason
        .intended
        .sort_by(|(left, said_left), (right, said_right)| {
            said_right
                .is_some()
                .cmp(&said_left.is_some())
                .then(left.cmp(right))
        });
    let own_reason = |job: &str| {
        said.get(job)
            .map_or_else(String::new, |&text| text.to_owned())
    };
    let mut cancelled: Vec<Uuid> = Vec::new();
    let mut members: Vec<_> = group.members().collect();
    members.sort_by_key(|member| member.job_key);
    for member in &members {
        let job = member.job_key;
        match member.status {
            RunStatus::Failed => reason.failed.push((
                job.to_owned(),
                failed_nodes
                    .get(job)
                    .cloned()
                    .unwrap_or_else(|| own_reason(job)),
            )),
            RunStatus::Skipped | RunStatus::Blocked => {
                reason
                    .blocked
                    .push((job.to_owned(), member.status, own_reason(job)));
            }
            RunStatus::Cancelled => cancelled.push(member.run_id),
            RunStatus::Success | RunStatus::Warn => {
                if let Some(attempt) = member.attempt.filter(|attempt| *attempt > 1) {
                    reason.recovered.push((job.to_owned(), attempt));
                }
            }
            _ => {}
        }
    }
    let wanted: Vec<Uuid> = match verdict {
        GroupVerdict::Cancelled => vec![parent_id],
        _ => cancelled.clone(),
    };
    let (transaction, found) =
        cancellations::<crate::runs::models::RunChangeRequest>(transaction, &wanted).await?;
    reason.cancelled = match verdict {
        GroupVerdict::Cancelled => found
            .get(&parent_id)
            .map(|cancel| cancel.by())
            .into_iter()
            .collect(),
        _ => members
            .iter()
            .filter(|member| cancelled.contains(&member.run_id))
            .map(|member| {
                found.get(&member.run_id).map_or_else(
                    || format!("{} cancelled", member.job_key),
                    |cancel| format!("{} {}", member.job_key, cancel.by()),
                )
            })
            .collect(),
    };
    let ran: BTreeSet<&str> = group.members().map(|member| member.job_key).collect();
    let declaration = group.declaration();
    if let Some(declaration) = declaration {
        reason.selects_nothing = (declaration.jobs.keys())
            .filter(|job| !ran.contains(job.as_str()))
            .cloned()
            .collect();
    }
    reason.warnings = nodes.values().map(|(node, _)| node.warning_count()).sum();
    Ok((transaction, render(&reason, verdict)))
}

/// The reason as one line, members by job and nodes by key within each part, each part naming at most `NAMED_PER_PART` members or nodes and counting the rest.
fn render(reason: &GroupReason, verdict: &GroupVerdict) -> String {
    let mut parts: Vec<String> = Vec::new();
    if matches!(verdict, GroupVerdict::Cancelled) {
        parts.extend(
            reason
                .cancelled
                .iter()
                .map(|cancel| format!("the group was {cancel}")),
        );
    }
    parts.extend(named(
        reason
            .failed
            .iter()
            .map(|(job, what)| format!("{job} failed: {what}")),
        "members failed",
    ));
    if !matches!(verdict, GroupVerdict::Cancelled) {
        parts.extend(named(
            reason.cancelled.iter().cloned(),
            "members were cancelled",
        ));
    }
    parts.extend(named(
        reason.blocked.iter().map(|(job, status, why)| {
            let ended = if *status == RunStatus::Skipped {
                "was skipped"
            } else {
                "was blocked"
            };
            format!("{job} {ended}: {why}")
        }),
        "members were skipped or blocked",
    ));
    parts.extend(named(
        reason
            .recovered
            .iter()
            .map(|(job, attempt)| format!("{job} succeeded on attempt {attempt}")),
        "members succeeded on a later attempt",
    ));
    parts.extend(named(
        reason.intended.iter().map(|(key, why)| {
            why.as_ref().map_or_else(
                || format!("{key} was not run on purpose"),
                |why| format!("{key} was not run on purpose: {why}"),
            )
        }),
        "nodes were not run on purpose",
    ));
    parts.extend(named(
        reason
            .selects_nothing
            .iter()
            .map(|job| format!("{job} selects nothing on this target")),
        "members select nothing on this target",
    ));
    match reason.warnings {
        0 => {}
        1 => parts.push("1 warning".to_owned()),
        count => parts.push(format!("{count} warnings")),
    }
    if parts.is_empty() {
        return "every member succeeded".to_owned();
    }
    parts.join("; ")
}

/// The parts naming each of `items` up to `NAMED_PER_PART`, then one part counting the rest as `more`.
fn named(items: impl Iterator<Item = String>, more: &str) -> Vec<String> {
    let mut items: Vec<String> = items.collect();
    let rest = items.len().saturating_sub(NAMED_PER_PART);
    items.truncate(NAMED_PER_PART);
    if rest > 0 {
        items.push(format!("{rest} more {more}"));
    }
    items
}

/// The first nonblank line of `message`, cut to `MESSAGE_CHARS` characters.
fn first_line(message: &str) -> Option<String> {
    let line = message
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    if line.chars().count() <= MESSAGE_CHARS {
        return Some(line.to_owned());
    }
    let cut: String = line.chars().take(MESSAGE_CHARS).collect();
    Some(format!("{cut}…"))
}
