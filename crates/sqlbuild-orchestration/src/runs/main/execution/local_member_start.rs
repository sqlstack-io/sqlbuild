//! Whether a locally built member runs, and what it is told of its upstream members, decided as a server group run decides it.

use crate::declarations::models::DependencyFailure;
use crate::group_outcomes::models::EndedNode;
use crate::runs::_helpers::groups::decisions::upstream_seeds;
use crate::runs::_helpers::groups::selection::upstream_jobs;
use crate::runs::models::{LocalGroupRun, LocalMemberStart, RunStatus};

/// How `member` starts once the members it waits for have ended: skipped under `on_failure = "skip"` when one did not succeed, naming the first failed node of the first such member; otherwise built with how their nodes ended, filtered as `on_failure = "run"` filters them.
#[must_use]
pub fn local_member_start(run: &LocalGroupRun, member: &str) -> LocalMemberStart {
    let upstream: Vec<&str> = upstream_jobs(&run.definition.jobs, member)
        .into_iter()
        .collect();
    let policy: DependencyFailure = run.definition.member_dependency_failure(member);
    let unsucceeded = upstream.iter().find_map(|job| {
        let end = run.ended.get(*job)?;
        (!matches!(end.status, RunStatus::Success | RunStatus::Warn)).then_some((*job, end))
    });
    if let (DependencyFailure::Skip, Some((job, end))) = (policy, unsucceeded) {
        let unfinished = end
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    node.status.as_str(),
                    "failed" | "skipped" | "cancelled" | "not_run"
                )
            })
            .min_by_key(|node| (node.status != "failed", node.key.clone()));
        return LocalMemberStart::Skip {
            reason: format!("skipped because {job} did not succeed"),
            cause: unfinished.map(|node| {
                node.skipped_because_of
                    .clone()
                    .unwrap_or_else(|| node.key.clone())
            }),
        };
    }
    let ended: Vec<EndedNode> = upstream
        .iter()
        .filter_map(|job| Some((*job, run.ended.get(*job)?)))
        .flat_map(|(job, end)| {
            end.nodes.iter().map(move |node| EndedNode {
                key: node.key.clone(),
                status: node.status.clone(),
                skipped_because_of: node.skipped_because_of.clone(),
                soft_skip: node.soft_skip,
                member: end.status,
                job: Some(job.to_owned()),
            })
        })
        .collect();
    LocalMemberStart::Run {
        upstream: upstream_seeds(&ended, policy == DependencyFailure::Run),
    }
}
