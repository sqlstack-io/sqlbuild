//! What a group member learns of how its upstream members' nodes ended, and why the group ended.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use sqlbuild_core::execution_graph::main::because_of::because_of;
use sqlbuild_core::execution_graph::main::verdict::verdict;
use sqlbuild_core::execution_graph::models::{
    ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict,
};

use uuid::Uuid;

use crate::declarations::models::JobGroupDefinition;
use crate::runs::models::RunStatus;

/// An upstream member a group member reads without waiting for, by `wait_for = { exclude }`, as it stood when the member was claimed: its latest attempt in the group run and that attempt's status, both absent when it had none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NotWaitedFor {
    pub job_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<RunStatus>,
}

/// A node a group member's build held back because of how a node of an upstream member ended, as one build of both would.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HeldBackNode {
    pub node_key: String,
    /// The node the skip started from, as one build names it, with its member's job and whether it failed or was not run.
    pub root: UpstreamRoot,
    /// The nodes from the root to this one: the upstream member's node next to its root, then this member's own nodes.
    pub chain: Vec<String>,
}

/// How a node of an upstream member of the group ended, which the member's build decides its own nodes from as one build of both would.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpstreamOutcome {
    pub node_key: String,
    pub outcome: UpstreamNodeOutcome,
    /// For a node that did not succeed, the node its skip started from, its own key when nothing else held it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<UpstreamRoot>,
}

/// The node a skip started from, its member's job, and whether it failed or was not run on purpose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpstreamRoot {
    pub node_key: String,
    pub job_key: Option<String>,
    pub kind: HeldBackKind,
}

impl UpstreamOutcome {
    /// The node and, when it has one, its root: the nodes a graph must hold to record it.
    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(self.node_key.clone())
            .chain(self.root.as_ref().map(|root| root.node_key.clone()))
    }

    /// The node, how it ended and, when it did not run, its root and why, as core's `seed_outcome` takes them.
    #[must_use]
    pub fn seed(&self) -> (&str, Outcome, Option<(&str, SkipCause)>) {
        let outcome = match self.outcome {
            UpstreamNodeOutcome::Succeeded => Outcome::Succeeded,
            UpstreamNodeOutcome::Failed => Outcome::Failed,
            UpstreamNodeOutcome::NotRun => Outcome::NotRun,
            UpstreamNodeOutcome::Kept => Outcome::Kept,
        };
        let held_by = self.root.as_ref().map(|root| {
            let cause = match root.kind {
                HeldBackKind::Failure => SkipCause::Failed,
                HeldBackKind::Skipped => SkipCause::NotRun,
            };
            (root.node_key.as_str(), cause)
        });
        (&self.node_key, outcome, held_by)
    }
}

/// How an upstream member's node ended, as far as the nodes reading it are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpstreamNodeOutcome {
    /// It built; readers run.
    Succeeded,
    /// It failed; readers do not run, and it is their root.
    Failed,
    /// It did not run; readers do not run either.
    NotRun,
    /// It did not run, but what it last produced stands, so readers may run.
    Kept,
}

/// Why a node was held back: its root failed, was cancelled or was left unrun by a member that failed, or a member that succeeded did not run it on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeldBackKind {
    Failure,
    Skipped,
}

/// One root failure of a group run: a failed member job's failed node, and what was held back because of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JobGroupRootFailure {
    pub job_key: String,
    /// Null when the job failed before any node, such as when its project couldn't load.
    pub node_key: Option<String>,
    /// The other member jobs holding a node skipped because of it, by key.
    pub blocked_jobs: Vec<String>,
    /// The first 20 nodes skipped because of it, or left unrun in its job, by key.
    pub blocked_nodes: Vec<String>,
    pub blocked_node_count: i64,
}

/// What held a run back, with its node counts: a group run's root failures, or a blocked member's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunRootCauses {
    /// The first 20 root failures.
    pub root_failures: Vec<JobGroupRootFailure>,
    pub root_failure_count: i64,
    pub failed_node_count: i64,
    pub skipped_node_count: i64,
    /// Skipped nodes whose cause another member job built; zero outside a group run.
    pub upstream_skipped_node_count: i64,
}

/// A node of an upstream member's latest ended attempt, as the member's worker reported it.
#[derive(Debug)]
pub(crate) struct EndedNode {
    pub(crate) key: String,
    pub(crate) status: String,
    /// The node its skip started from, as its build named it; none when nothing else held it back.
    pub(crate) skipped_because_of: Option<String>,
    /// Whether it skipped softly: kept what it last produced, or, for a load, is its own root.
    pub(crate) soft_skip: bool,
    /// How the member it is in ended.
    pub(crate) member: RunStatus,
    /// The job of the member it is in.
    pub(crate) job: Option<String>,
}

/// Why a group run ended as it did, from its members' latest attempts.
#[derive(Debug, Default)]
pub(crate) struct GroupReason {
    /// Each member that failed, with what failed in it: its first failed node with code and message, else its own reason.
    pub(crate) failed: Vec<(String, String)>,
    /// Each member skipped or blocked because something upstream did not succeed, with its own reason naming it.
    pub(crate) blocked: Vec<(String, RunStatus, String)>,
    /// The cancels that ended members, or the group's own cancel.
    pub(crate) cancelled: Vec<String>,
    /// Each member whose latest attempt, after its first, succeeded, with that attempt.
    pub(crate) recovered: Vec<(String, u8)>,
    /// Each node a member that succeeded did not run on purpose, with the reason it gave.
    pub(crate) intended: Vec<(String, Option<String>)>,
    /// The group's members that select nothing on its target, so never ran.
    pub(crate) selects_nothing: Vec<String>,
    /// The warnings the group's nodes reported.
    pub(crate) warnings: i64,
}

/// Where the skips a build records started: for each node kept because a node above it skipped softly, the node that skip started from, so a node kept because of it names that start, in one build and across a group's members alike; and the upstream member job the skip or keep of each seeded, held or kept node traces to.
#[derive(Debug, Default)]
pub struct SkipStarts {
    roots: HashMap<String, String>,
    jobs: HashMap<String, String>,
}

/// Where the skip of one node that does not run started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkipStart {
    /// The node the skip started from, by graph id such as `model:orders`.
    pub root: String,
    /// The job of the upstream member that root belongs to; none for a node of this build.
    pub job_key: Option<String>,
    /// Whether the root failed rather than was not run.
    pub failed: bool,
    /// The direct upstream the node read its verdict from; none when the node is the root.
    pub because_of: Option<String>,
}

impl SkipStarts {
    /// Note that `node` was kept because of `root`, itself named by where its own skip started, and traces to the member job `root` does; a load names itself, as a build that finds its table missing holds its readers back because of it.
    pub fn keep(&mut self, node: &str, root: &str) {
        if let Some(job) = self.job(root) {
            self.jobs.insert(node.to_owned(), job);
        }
        if !node.starts_with("source:") {
            let start: String = self.start(root);
            self.roots.insert(node.to_owned(), start);
        }
    }

    /// Note the member job of the root each of the `seeds` a member's build records traces to.
    pub(crate) fn seeded(&mut self, seeds: &[UpstreamOutcome]) {
        self.jobs = seeds
            .iter()
            .filter_map(|seed| Some((seed.node_key.clone(), seed.root.as_ref()?.job_key.clone()?)))
            .collect();
    }

    /// Note the member job of the root each node the seeds hold back traces to.
    pub fn held(&mut self, held: &[HeldBackNode]) {
        self.jobs.extend(
            held.iter()
                .filter_map(|node| Some((node.node_key.clone(), node.root.job_key.clone()?))),
        );
    }

    /// `verdict`, a kept one naming where the skip it keeps for started.
    #[must_use]
    pub fn name(&self, verdict: Verdict) -> Verdict {
        match verdict {
            Verdict::Keep { root } => Verdict::Keep {
                root: self.start(&root),
            },
            other => other,
        }
    }

    /// Where the skip of `node` in `graph`, given `outcomes`, started; none when it runs.
    #[must_use]
    pub fn origin(
        &self,
        graph: &ExecutionGraph,
        outcomes: &Outcomes,
        node: &str,
    ) -> Option<SkipStart> {
        let raw: Verdict = verdict(graph, outcomes, node);
        let job_key: Option<String> = self.job(node).or_else(|| match &raw {
            Verdict::Keep { root } => self.job(root),
            _ => None,
        });
        let (root, failed) = match self.name(raw) {
            Verdict::Run => return None,
            Verdict::Skip { root, cause } => (root, cause == SkipCause::Failed),
            Verdict::Keep { root } => (root, false),
        };
        Some(SkipStart {
            root,
            job_key,
            failed,
            because_of: because_of(graph, outcomes, node),
        })
    }

    fn start(&self, root: &str) -> String {
        self.roots
            .get(root)
            .map_or_else(|| root.to_owned(), Clone::clone)
    }

    fn job(&self, id: &str) -> Option<String> {
        self.jobs.get(id).cloned()
    }
}

/// One job group built locally, its members one at a time in order: the group's declaration and how each member that has ended ended, which the members after it start from.
#[derive(Clone, Debug)]
pub struct LocalGroupRun {
    pub definition: JobGroupDefinition,
    pub ended: BTreeMap<String, LocalMemberEnd>,
}

/// How a locally built member ended: its outcome and each node it recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalMemberEnd {
    pub status: RunStatus,
    pub nodes: Vec<LocalNodeResult>,
}

/// One node a locally built member recorded, as its build reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalNodeResult {
    pub key: String,
    /// `success`, `warn`, `failed`, `skipped`, `cancelled` or `not_run`.
    pub status: String,
    pub skipped_because_of: Option<String>,
    pub soft_skip: bool,
}

/// What a locally built member does once the members it runs after have ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalMemberStart {
    /// Build it, told how its upstream members' nodes ended; empty when every one succeeded.
    Run { upstream: Vec<UpstreamOutcome> },
    /// Don't build it: every node of `selection` ends skipped because of `cause`, and the member for `reason`.
    Skip {
        reason: String,
        cause: Option<String>,
    },
}
