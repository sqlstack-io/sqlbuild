//! A group run's root failures: each failed member's failed nodes, with the other jobs and the nodes held back because of each.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use uuid::Uuid;

use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::types::ListedNodeFields;
use dagnet_server::groups::models::RunStatus;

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
