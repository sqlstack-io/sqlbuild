//! Failed nodes block only their lineage dependents inside a group, unless the member's policy says otherwise.

use std::collections::{BTreeMap, BTreeSet};

use crate::declarations::models::DependencyFailure;
use crate::runs::_helpers::groups::context::load_group;
use crate::runs::_helpers::lifecycle::error_text::finished_failure;
use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::constants::UNFINISHED_NODE_STATUSES;
use crate::runs::models::{
    HeldBackKind, HeldBackNode, JobGroupContext, JobGroupMember, QueueWait, RunRequest, RunStatus,
};
use crate::runs::types::{EndedNode, SkippedNodes};
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

pub(crate) async fn child_ready(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, waits) = child_waits(transaction, request).await?;
    Ok((transaction, waits.is_empty()))
}

/// What holds a group child back: its group not running, or upstream jobs of the group not finished.
pub(crate) async fn child_waits(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, Vec<QueueWait>), ControlError> {
    let Some(parent_id) = request.parent_run_id else {
        return Ok((transaction, Vec::new()));
    };
    let (transaction, group) = load_group(transaction, parent_id).await?;
    let waits = group_child_waits(&group, request)?;
    Ok((transaction, waits))
}

/// What holds `request`, a child of `group`, back, from the group already loaded.
pub(crate) fn group_child_waits(
    group: &JobGroupContext,
    request: &RunRequest,
) -> Result<Vec<QueueWait>, ControlError> {
    let parent_id = group.parent.request_json.run_id;
    let name = request
        .job_key
        .as_ref()
        .ok_or_else(|| ControlError::Invalid("group child has no job".into()))?;
    let parent_name = group
        .parent
        .request_json
        .job_key
        .as_ref()
        .ok_or_else(|| ControlError::Invalid("group has no declaration".into()))?;
    let declaration = &group.definitions.groups[parent_name];
    let dependencies = upstream_jobs(&declaration.jobs, name);
    if group.parent.state.status != RunStatus::Running
        || group.parent.state.cancel_requested_at.is_some()
        || (declaration.member_dependency_failure(name) == DependencyFailure::Skip
            && failed_upstream(group, &dependencies).is_some())
    {
        return Ok(vec![QueueWait::GroupParent { run_id: parent_id }]);
    }
    let waits: Vec<QueueWait> = group
        .members()
        .filter(|member| dependencies.contains(member.job_key) && !member.status.is_terminal())
        .map(|member| QueueWait::UpstreamJob {
            run_id: member.run_id,
            job_key: member.job_key.to_owned(),
            attempt: member.attempt,
        })
        .collect();
    Ok(waits)
}

/// The upstream member, of `dependencies`, that ended without success, the root cause first: one that failed, then one that was cancelled, before one only skipped or blocked because of them; none while any still runs.
pub(crate) fn failed_upstream<'a>(
    group: &'a JobGroupContext,
    dependencies: &BTreeSet<&str>,
) -> Option<JobGroupMember<'a>> {
    let upstream: Vec<JobGroupMember<'a>> = group
        .members()
        .filter(|member| dependencies.contains(member.job_key))
        .collect();
    if upstream.iter().any(|member| !member.status.is_terminal()) {
        return None;
    }
    upstream
        .into_iter()
        .filter(|member| !matches!(member.status, RunStatus::Success | RunStatus::Warn))
        .min_by_key(|member| match member.status {
            RunStatus::Skipped | RunStatus::Blocked => 2,
            RunStatus::Cancelled => 1,
            _ => 0,
        })
}

/// The members `name` waits for, through the group's ordering.
pub(crate) fn member_dependencies<'a>(group: &'a JobGroupContext, name: &str) -> BTreeSet<&'a str> {
    group
        .parent
        .request_json
        .job_key
        .as_ref()
        .and_then(|parent| group.definitions.groups.get(parent))
        .map(|declaration| upstream_jobs(&declaration.jobs, name))
        .unwrap_or_default()
}

/// Nodes the worker skips because a sibling member's node did not succeed, each naming its root, as one build of the same nodes would: a skip travels only through nodes that did not run, the member's own or those another member left unfinished, and stops at a node another member built or one outside the group, whose relation stands. Each recorded cause is followed to the node that ended first, and a failure wins over a skip made on purpose. A root counts as made on purpose when it was skipped or not run in a member that succeeded; those skip under every policy, while for a member whose policy is `run` failures count only from a cancelled member, which a person stopped on purpose. Also each root made on purpose, with the reason its member gave, and for each node held back, its root's member, why and the chain of nodes from the root to it.
pub(crate) async fn skipped_nodes(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, SkippedNodes), ControlError> {
    let Some(parent_id) = request.parent_run_id else {
        return Ok((transaction, SkippedNodes::default()));
    };
    let (transaction, group) = load_group(transaction, parent_id).await?;
    let runs_regardless = group
        .parent
        .request_json
        .job_key
        .as_ref()
        .and_then(|parent| group.definitions.groups.get(parent))
        .zip(request.job_key.as_deref())
        .is_some_and(|(declaration, name)| {
            declaration.member_dependency_failure(name) == DependencyFailure::Run
        });
    let (transaction, rows) = query(transaction,
        &format!("SELECT n.node_key, n.status, n.skipped_because_of, e.payload, r.status AS member_status, r.job_key \
         FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
         LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
         WHERE r.parent_run_id=$1 AND r.run_id<>$2 AND n.kind='node' AND n.status IN ({UNFINISHED_NODE_STATUSES}) \
         AND NOT {SUPERSEDED_CHILD}"),
        vec![Parameter::Id(parent_id), Parameter::Id(request.run_id)]).await?;
    let ended: BTreeMap<String, EndedNode> = rows
        .into_iter()
        .filter_map(|row| {
            let key = row.get("node_key")?.as_str()?.to_owned();
            let text = |column: &str| row.get(column)?.as_str().map(str::to_owned);
            let node = EndedNode {
                status: text("status")?,
                cause: text("skipped_because_of").unwrap_or_else(|| key.clone()),
                message: finished_failure(&row["payload"])
                    .ok()
                    .and_then(|(message, _)| message),
                member: text("member_status")?,
                job: text("job_key"),
            };
            Some((key, node))
        })
        .collect();
    let causes = |key: &'_ str| -> Vec<String> {
        let mut chain: Vec<String> = vec![key.to_owned()];
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut current = key;
        while let Some(node) = ended.get(current) {
            if node.cause == current || !seen.insert(current) {
                break;
            }
            current = &node.cause;
            chain.push(current.to_owned());
        }
        chain
    };
    let root_of = |key: &str| -> String { causes(key).pop().unwrap_or_default() };
    let on_purpose = |root: &str| {
        ended.get(root).is_some_and(|node| {
            matches!(node.status.as_str(), "skipped" | "not_run")
                && matches!(node.member.as_str(), "success" | "warn")
        })
    };
    let roots: BTreeMap<&str, (String, bool)> = ended
        .iter()
        .map(|(key, node)| {
            let root = root_of(key);
            let intended = on_purpose(&root);
            (key.as_str(), (root, intended, node.member == "cancelled"))
        })
        .filter(|(_, (_, intended, cancelled))| *intended || !runs_regardless || *cancelled)
        .map(|(key, (root, intended, _))| (key, (root, intended)))
        .collect();
    if roots.is_empty() {
        return Ok((transaction, SkippedNodes::default()));
    }
    let nodes = snapshot_nodes(&transaction.store, request.snapshot_id).await?;
    let mut skipped: SkippedNodes = SkippedNodes::default();
    for selected in &request.selection {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut came_from: BTreeMap<&str, &str> = BTreeMap::new();
        let mut pending = vec![selected.as_str()];
        let mut found: Option<(&str, &(String, bool))> = None;
        while let Some(key) = pending.pop() {
            if !seen.insert(key) {
                continue;
            }
            if let Some(hit) = roots.get(key) {
                if found.is_none_or(|(_, (root, intended))| (*intended, root) > (hit.1, &hit.0)) {
                    found = Some((key, hit));
                }
                continue;
            }
            if !request.selection.contains(key) && !ended.contains_key(key) {
                continue;
            }
            if let Some(node) = nodes.get(key)
                && let Some(deps) = node
                    .definition
                    .get("deps")
                    .and_then(serde_json::Value::as_array)
            {
                for dep in deps.iter().filter_map(serde_json::Value::as_str) {
                    came_from.entry(dep).or_insert(key);
                    pending.push(dep);
                }
            }
        }
        let Some((reached, (root, intended))) = found else {
            continue;
        };
        skipped.roots.insert(selected.clone(), root.clone());
        if *intended {
            let reason = ended
                .get(root.as_str())
                .and_then(|node| node.message.clone());
            skipped.intended.insert(root.clone(), reason);
        }
        let mut chain: Vec<String> = causes(reached);
        chain.reverse();
        let mut at = reached;
        while at != selected.as_str() {
            let Some(&next) = came_from.get(at) else {
                break;
            };
            chain.push(next.to_owned());
            at = next;
        }
        skipped.held_back.push(HeldBackNode {
            node_key: selected.clone(),
            root: root.clone(),
            root_job: ended.get(root.as_str()).and_then(|node| node.job.clone()),
            kind: if *intended {
                HeldBackKind::Skipped
            } else {
                HeldBackKind::Failure
            },
            chain,
        });
    }
    Ok((transaction, skipped))
}

/// Completed jobs omitted from a retry do not sever explicit ordering between retained jobs.
fn upstream_jobs<'a>(
    edges: &'a BTreeMap<String, BTreeSet<String>>,
    name: &str,
) -> BTreeSet<&'a str> {
    let mut ancestors: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = edges[name].iter().map(String::as_str).collect();
    while let Some(name) = pending.pop() {
        if ancestors.insert(name) {
            pending.extend(edges[name].iter().map(String::as_str));
        }
    }
    ancestors
}
