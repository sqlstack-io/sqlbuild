//! `root_failures`: ordered by job, then node, each with what it held back; empty while no member has failed.

use crate::run_core::group_outcomes::models::JobGroupRootFailure;
use crate::run_core::runs::_helpers::groups::lifecycle::latest_member_nodes;
use crate::run_core::runs::_helpers::groups::root_failures::{
    FailedNode, Member, failed_jobs, failed_roots, held_by,
};
use crate::run_core::runs::constants::RUN_FAILURE_NODE_LIMIT;
use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::types::{ListedNodeFields, RunHost};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Ordered by job, then node, each with what it held back; empty while no member has failed.
pub(crate) async fn root_failures<H: RunHost>(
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
