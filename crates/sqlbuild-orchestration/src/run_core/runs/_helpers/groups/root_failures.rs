//! A group run's root failures: each failed member's failed nodes, with the other jobs and the nodes held back because of each.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use uuid::Uuid;

use crate::run_core::group_outcomes::models::JobGroupRootFailure;
use crate::run_core::runs::_helpers::groups::lifecycle::latest_member_nodes;
use crate::run_core::runs::constants::RUN_FAILURE_NODE_LIMIT;
use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::types::ListedNodeFields;
use crate::run_core::runs::types::RunHost;
use dagnet_server::groups::models::RunStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A root failure's job, and its failed node; none when the job failed before any node.
type Root = (String, Option<String>);

/// A node that failed in one attempt of a member job.
#[derive(Deserialize)]
pub(crate) struct FailedNode {
    run_id: Uuid,
    node_key: String,
}

/// One attempt of a member job in the group run.
#[derive(Deserialize)]
pub(crate) struct Member {
    pub(crate) run_id: Uuid,
    pub(crate) job_key: Option<String>,
    pub(crate) status: RunStatus,
    pub(crate) rerun_of_run_id: Option<Uuid>,
}

/// What one root failure held back: the other jobs, and the nodes, by key.
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) jobs: BTreeSet<String>,
    pub(crate) nodes: BTreeSet<String>,
}

/// Each failed job's deciding attempt: its latest, or before cancelled ones the first that ended, as the group's own outcome reads it.
pub(crate) fn failed_jobs(members: &[Member]) -> BTreeMap<String, Uuid> {
    let by_id: BTreeMap<Uuid, &Member> = members.iter().map(|m| (m.run_id, m)).collect();
    let mut latest: BTreeMap<Uuid, (usize, &Member)> = BTreeMap::new();
    for member in members {
        let (first, attempts) = first_attempt(&by_id, member);
        if latest.get(&first).is_none_or(|(seen, _)| attempts > *seen) {
            latest.insert(first, (attempts, member));
        }
    }
    latest
        .into_values()
        .map(|(_, member)| deciding_attempt(&by_id, member))
        .filter(|member| member.status == RunStatus::Failed)
        .filter_map(|member| Some((member.job_key.clone()?, member.run_id)))
        .collect()
}

/// `member`, or the attempt before it and any cancelled ones before that.
fn deciding_attempt<'a>(by_id: &BTreeMap<Uuid, &'a Member>, member: &'a Member) -> &'a Member {
    let mut attempt = member;
    while let Some(earlier) = attempt
        .rerun_of_run_id
        .and_then(|id| by_id.get(&id))
        .filter(|_| attempt.status == RunStatus::Cancelled)
    {
        attempt = earlier;
    }
    attempt
}

/// The first attempt `member` retries in the group run, and how many attempts lead from it to `member`.
fn first_attempt(by_id: &BTreeMap<Uuid, &Member>, member: &Member) -> (Uuid, usize) {
    let (mut run, mut attempts) = (member, 1);
    while let Some(earlier) = run.rerun_of_run_id.and_then(|id| by_id.get(&id)) {
        (run, attempts) = (earlier, attempts + 1);
    }
    (run.run_id, attempts)
}

/// Each failed job's failed nodes in its deciding attempt, or the job alone when none of them failed.
pub(crate) fn failed_roots(
    failed_jobs: &BTreeMap<String, Uuid>,
    failed_nodes: &[FailedNode],
) -> BTreeMap<Root, Held> {
    let job_of: BTreeMap<Uuid, &String> =
        failed_jobs.iter().map(|(job, run)| (*run, job)).collect();
    let mut roots: BTreeMap<Root, Held> = BTreeMap::new();
    for node in failed_nodes {
        if let Some(job) = job_of.get(&node.run_id) {
            roots.insert(
                ((*job).clone(), Some(node.node_key.clone())),
                Held::default(),
            );
        }
    }
    for job in failed_jobs.keys() {
        if first_root(&roots, job).is_none() {
            roots.insert((job.clone(), None), Held::default());
        }
    }
    roots
}

/// The first root failure of `job`, by node.
fn first_root(roots: &BTreeMap<Root, Held>, job: &str) -> Option<Root> {
    roots.keys().find(|(root_job, _)| root_job == job).cloned()
}

/// The root failure that held `node` back: the failed node a skipped node names, or its job's first root for a node a failed job never reached.
pub(crate) fn held_by<N: ListedNodeFields>(
    roots: &BTreeMap<Root, Held>,
    (builders, failed_jobs): (&BTreeMap<&str, Vec<&str>>, &BTreeMap<String, Uuid>),
    (job, node): (&str, &N),
) -> Option<Root> {
    if node.status() == NodeOutcome::NotRun.as_str() && failed_jobs.contains_key(job) {
        return first_root(roots, job);
    }
    if node.status() != NodeOutcome::Skipped.as_str() {
        return None;
    }
    let cause = node.skipped_because_of()?;
    let builders = builders.get(cause)?;
    builders
        .iter()
        .map(|builder| ((*builder).to_owned(), Some(cause.to_owned())))
        .find(|root| roots.contains_key(root))
        .or_else(|| {
            builders
                .iter()
                .find_map(|builder| first_root(roots, builder))
        })
}

/// Ordered by job, then node, each with what it held back; empty while no member has failed.
pub(crate) async fn group_root_failures<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, Vec<JobGroupRootFailure>), ControlError> {
    let (transaction, members): (_, Vec<Member>) = query_records(
        transaction,
        "SELECT run_id, job_key, status, rerun_of_run_id FROM {prefix}runs WHERE parent_run_id=$1",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let failed_jobs = failed_jobs(&members);
    if failed_jobs.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let (transaction, failed_nodes): (_, Vec<FailedNode>) = query_records(
        transaction,
        "SELECT n.run_id, n.node_key FROM {prefix}run_nodes n JOIN {prefix}runs r ON r.run_id=n.run_id \
         WHERE r.parent_run_id=$1 AND n.kind='node' AND n.status=$2",
        vec![
            Parameter::Id(parent_id),
            Parameter::Text(NodeOutcome::Failed.as_str().into()),
        ],
    )
    .await?;
    let job_of: BTreeMap<Uuid, &str> = members
        .iter()
        .map(|member| (member.run_id, member.job_key.as_deref().unwrap_or_default()))
        .collect();
    let (transaction, latest) = latest_member_nodes::<H>(transaction, parent_id).await?;
    let mut builders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for ((first, _), node) in &latest {
        if node.status() != NodeOutcome::Skipped.as_str()
            && let Some(job) = job_of.get(first)
        {
            builders.entry(node.node_key()).or_default().push(job);
        }
    }
    let mut roots = failed_roots(&failed_jobs, &failed_nodes);
    for ((first, _), node) in &latest {
        let Some(&job) = job_of.get(first) else {
            continue;
        };
        let Some(root) = held_by(&roots, (&builders, &failed_jobs), (job, node)) else {
            continue;
        };
        let entry = roots
            .get_mut(&root)
            .ok_or_else(|| ControlError::Invalid("root failure is missing".into()))?;
        if job != root.0 {
            entry.jobs.insert(job.to_owned());
        }
        entry.nodes.insert(node.node_key().to_owned());
    }
    let limit = usize::try_from(RUN_FAILURE_NODE_LIMIT).unwrap_or_default();
    let failures: Vec<JobGroupRootFailure> = roots
        .into_iter()
        .map(|((job_key, node_key), held)| JobGroupRootFailure {
            job_key,
            node_key,
            blocked_jobs: held.jobs.into_iter().collect(),
            blocked_node_count: i64::try_from(held.nodes.len()).unwrap_or(i64::MAX),
            blocked_nodes: held.nodes.into_iter().take(limit).collect(),
        })
        .collect();
    Ok((transaction, failures))
}
