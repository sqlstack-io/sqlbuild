//! The command planner the server is built with; the CLI owns the grammar and the selector resolver.

use crate::credentials::models::PermissionScope;
use std::collections::{BTreeMap, BTreeSet};

use crate::runs::models::{
    CommandPlan, PastRunResults, PlannerResource, PublicationCache, PublishedJobs, RunStatus,
    SelectionProblem, SelectionVocabulary,
};

/// Each past run a command's selectors name, by the run ID as typed.
pub type PastRuns = BTreeMap<String, PastRunResults>;

/// Index one publication's nodes and jobs for repeated planning; pure and side-effect free, so it runs on a blocking thread.
pub type Preparer =
    fn(Vec<PlannerResource>, PublishedJobs) -> std::sync::Arc<dyn PreparedPublication>;

/// Index a publication once with the CLI's selector graph, then parse and resolve commands against it.
pub trait CommandPlanner: Send + Sync {
    /// The function that indexes a publication, which the server calls off its async workers.
    fn preparer(&self) -> Preparer;

    /// One publication's nodes and jobs, indexed for repeated planning.
    fn prepare(
        &self,
        resources: Vec<PlannerResource>,
        jobs: PublishedJobs,
    ) -> std::sync::Arc<dyn PreparedPublication> {
        (self.preparer())(resources, jobs)
    }

    /// The publications this planner has prepared, kept between requests because snapshots never change.
    fn publications(&self) -> &PublicationCache;
}

/// One indexed publication: parse `command` with the CLI's grammar and resolve its selectors over it.
pub trait PreparedPublication: std::fmt::Debug + Send + Sync {
    /// The run IDs, as typed, that `run:`, `failed:` and `skipped:` selectors in `texts` name, so the caller can read those runs.
    fn run_selector_ids(&self, texts: &[String]) -> BTreeSet<String>;

    /// The verb, exact node keys and validated settings, or why the command is refused; `job:` selects published jobs and run selectors the `past` runs.
    fn plan(&self, command: &[String], past: &PastRuns) -> Result<CommandPlan, String>;

    /// The sorted keys `sqb build --select <select> --exclude <exclude>` selects, given `(select, exclude)`, or why it refuses them; each text holds space-separated selectors.
    fn evaluate(
        &self,
        selectors: (&str, &str),
        past: &PastRuns,
    ) -> Result<Vec<String>, Box<SelectionProblem>>;

    /// Every value each selector type takes here, with its node count; `snapshot_id` is left for the caller.
    fn vocabulary(&self) -> SelectionVocabulary;

    /// When `command` is a build whose selection resolves to a job group: how it builds the groups; `None` for any other command, or why the command is refused.
    fn grouped_build(&self, _command: &[String]) -> Result<Option<JobGroupBuild>, String> {
        Ok(None)
    }
}

/// How a build's selection builds the job groups it resolves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobGroupBuild {
    /// One group, alone or narrowed, however spelled: its name and, for each member that selects a node, its name and the command building that member alone, narrowed the same way.
    Members(String, Vec<(String, Vec<String>)>),
    /// Groups built together with other groups or nodes, which no group's run builds.
    Merged(Vec<String>),
}

/// When a frozen command names one group: the group and each member with its own frozen request.
pub(crate) type FrozenJobGroup = Option<(String, Vec<(String, crate::runs::models::RunRequest)>)>;

/// A frozen command and, when it names one group, the group with each member's own frozen request.
pub(crate) type FrozenCommand = (crate::runs::models::FrozenAdhoc, FrozenJobGroup);

/// Which runs of one location and target to list.
#[derive(Clone, Debug)]
pub enum RunsListing {
    /// Newest first: at most this many, after the queue time and ID of a previous page's last run.
    Newest(u32, Option<(chrono::DateTime<chrono::Utc>, uuid::Uuid)>),
    /// Newest first like `Newest`, only the runs that select this node.
    Selecting(
        String,
        u32,
        Option<(chrono::DateTime<chrono::Utc>, uuid::Uuid)>,
    ),
    /// Queued runs in claim order, at most this many, each with its queue state.
    Queue(u32),
}

/// What the API hands runs to workers with: their Docker images and the command planner.
pub type RunHandoff = (
    Vec<crate::api::models::DockerImageSource>,
    std::sync::Arc<dyn CommandPlanner>,
);

/// A permission a launch needs, and the pinned job whose settings it is needed for, if any.
pub(crate) type ExecutionScope = (PermissionScope, Option<String>);

/// Publications prepared once per snapshot, least recently used first out within each location and target.
pub(crate) type SnapshotSlots = crate::snapshots::models::SnapshotCells<
    (uuid::Uuid, String),
    std::sync::Arc<crate::runs::models::CachedPublication>,
>;

/// The `(message, phase)` failure and the warnings a node's finishing fact reports.
pub(crate) type NodeReport = ((Option<String>, Option<String>), Vec<String>);

/// A failed node's error text and failure phase, both `None` once its fact was pruned or when this release can't read it.
pub(crate) type NodeFailure = (Option<String>, Option<String>);

/// Each group node's outcome and the node whose failure skipped it, by node key, as `run_verdict` reads them.
pub(crate) type GroupNodeFacts =
    BTreeMap<String, (crate::runs::models::NodeOutcome, Option<String>)>;

/// A queued member that ends skipped, with the job it depends on that ended without success, the root cause first.
pub(crate) type MemberSkip<'a> = (
    &'a crate::runs::models::RunRequest,
    crate::runs::models::JobGroupMember<'a>,
);

/// How a group run whose members have all ended ends.
#[derive(Debug)]
pub(crate) enum GroupVerdict {
    /// Someone cancelled the group run.
    Cancelled,
    Failed,
    /// Members were cancelled, and nothing failed: the group ends cancelled, naming them.
    MembersCancelled,
    Warn,
    Success,
}

/// What a group member skips because another member's node did not succeed.
#[derive(Debug, Default)]
pub(crate) struct SkippedNodes {
    /// Each node it skips, with the node its skip started from.
    pub(crate) roots: BTreeMap<String, String>,
    /// Each root another member did not run on purpose, with the reason it gave.
    pub(crate) intended: BTreeMap<String, Option<String>>,
    /// Each node it skips, as its launch records it.
    pub(crate) held_back: Vec<crate::runs::models::HeldBackNode>,
}

/// A node another member of the group ended without success, as the member's latest attempt left it.
#[derive(Debug)]
pub(crate) struct EndedNode {
    pub(crate) status: String,
    /// The node it was skipped because of, or its own key when it was not skipped because of another.
    pub(crate) cause: String,
    pub(crate) message: Option<String>,
    /// How the member it is in ended.
    pub(crate) member: String,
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
