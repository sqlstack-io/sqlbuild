//! Frozen run requests and the run, node and claim records the control store keeps.

use crate::discovered_sets::types::DiscoveredSets;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use dagnet_server::groups::models::{RunStatus, VersionPolicy};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::declarations::models::ShownVariable;
use crate::run_core::group_outcomes::models::{HeldBackNode, UpstreamOutcome};
use crate::run_core::lost_runs::models::ConfirmedFrom;
use crate::run_core::runs::_helpers::lifecycle::error_text::bounded_error_text;
use crate::run_core::runs::constants::NODES_HELD_BACK_EVENT;
use crate::run_core::runs::constants::RUN_TERMINATED_EVENT;
use crate::run_core::runs::constants::UNTAGGED_STATEMENTS_EVENT;
use crate::run_core::runs::models::{
    NodeLogLevel, NodeOutcome, RunKind, RunOrigin, RunQueueState, RunReasonCode, RunRetry,
    SkippedVersion, StaleRead,
};
use crate::runs::_helpers::lifecycle::narrowing;
use crate::runs::constants::{
    LOST_RUN_BLOCK_CLEARED_EVENT, RUN_LAUNCHED_EVENT, SINK_DELIVERIES_EVENT,
    STATEMENTS_CONFIRMED_STOPPED_EVENT, WAREHOUSE_DEADLINE_EVENT, WAREHOUSE_USER_EVENT,
};
use crate::runs::types::CommandPlanner;
use dagnet_server::declarations::models::PoolSlots;
use dagnet_server::runs::constants::{
    CANCEL_REQUESTED_EVENT, FORCE_CANCEL_REQUESTED_EVENT, NODE_STOPPING_EVENT,
};

/// What a run does, read from its frozen request; a request without a command builds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct RunWork {
    pub command: RunCommand,
    /// The target a clone run copies from; null for every other run.
    pub clone_from: Option<String>,
}

/// The `sqb` command a run executes; a job run executes its job's, and a group run builds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunCommand {
    #[default]
    Build,
    Test,
    Seed,
    Audit,
    Freshness,
    /// Copies relations, views and functions from another target; each one is a run node.
    Clone,
    /// Archives, drops and prunes what the target no longer builds; each object it touches is a run node.
    Janitor,
}

impl RunCommand {
    /// Every command, in the order `as_str` lists them.
    pub const ALL: [Self; 7] = [
        Self::Build,
        Self::Test,
        Self::Seed,
        Self::Audit,
        Self::Freshness,
        Self::Clone,
        Self::Janitor,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Test => "test",
            Self::Seed => "seed",
            Self::Audit => "audit",
            Self::Freshness => "freshness",
            Self::Clone => "clone",
            Self::Janitor => "janitor",
        }
    }

    /// The command a planned verb runs, when workers run it.
    #[must_use]
    pub fn of_verb(verb: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|command| command.as_str() == verb)
    }

    /// Build is the default, so job requests serialize as they always have.
    #[must_use]
    pub fn is_build(&self) -> bool {
        *self == Self::Build
    }
}

/// Typed CLI cursor bounds: the start is included, a timestamp end is not, and an integer end is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunWindow {
    Timestamp {
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    },
    Integer {
        start: i64,
        end: i64,
    },
}

/// The authorized selection and pinned execution inputs are immutable once requested.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunRequest {
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub snapshot_id: Uuid,
    pub image_id: Option<String>,
    pub kind: RunKind,
    #[serde(default, skip_serializing_if = "RunCommand::is_build")]
    pub command: RunCommand,
    pub origin: RunOrigin,
    pub job_key: Option<String>,
    pub parent_run_id: Option<Uuid>,
    pub root_run_id: Uuid,
    pub trigger_id: Option<Uuid>,
    pub tick_id: Option<Uuid>,
    pub rerun_of_run_id: Option<Uuid>,
    pub requested_by: String,
    pub priority: i64,
    pub selection: BTreeSet<String>,
    pub write_set: BTreeSet<String>,
    pub settings: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<RunWindow>,
    /// Each pool the run takes, its amount and the pool's limit frozen with it; the server's cap may lower the limit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pools: BTreeMap<String, PoolSlots>,
    /// The selectors a person narrowed a job run with; reruns copy it with the rest of the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrowing: Option<RunNarrowing>,
    /// The jobs an ad-hoc build's selection names, each pinned to its frozen nodes and settings.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub jobs: BTreeMap<String, PinnedJob>,
    /// The build-wide settings those jobs give where `settings` is silent; they decide its gates and write set.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub job_settings: BTreeMap<String, serde_json::Value>,
    /// Set on an automatic retry of a failed run, which is not claimed before `not_before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RunRetry>,
    /// Which attempt of its member job a group child is, from the second on; the first leaves it unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_attempt: Option<u8>,
    /// The first run of this run's rerun chain, read as `ctx.root_run_id`; unset for the first run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_run_id: Option<Uuid>,
    /// A group member's stale inputs, found when it started; empty for every other run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale_reads: Vec<StaleRead>,
    /// The group a build naming jobs runs as, kept by its parent run; unset for every other run, a declared group's included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub adhoc_group: Option<Box<crate::adhoc_groups::models::AdhocGroup>>,
    /// A group run's singular audits that run on their own, each with the member jobs that run it, as the run it reruns recorded them; empty for every other run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub member_audits: BTreeMap<String, BTreeSet<String>>,
    /// Set on a person's `load`, which workers run as a build that only loads, so its cursor window must bound every loader.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub load: bool,
    /// Set on a person's run whose cursor window came from the past run its selectors name, not from its own flags.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inherited_window: bool,
    /// The `sink:<model>.<sink>` keys a person's command named itself, rather than reached through their models; its worker selects them back as named, so a sink whose model fails is refused. Empty on runs recorded before these were kept.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub named_sinks: BTreeSet<String>,
}

/// A trusted operator names a published job; execution inputs are never supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct JobRunRequest {
    /// A new random (UUID v4) or time-ordered (UUID v7) ID; name-based (v5) IDs are refused as the server derives those.
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub job_key: String,
    pub reason: String,
    pub priority: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<RunWindow>,
    /// Rebuild every selected model from scratch; it rewrites history, as a window does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_refresh: bool,
    /// Narrow the job with `sqb build` selectors; only nodes already in the job can remain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub select: Vec<String>,
    /// Leave nodes out of the job with `sqb build` selectors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunRecord {
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub snapshot_id: Uuid,
    /// The published version the run executes, read from its snapshot.
    #[serde(default)]
    pub snapshot_generation: Option<i64>,
    #[serde(default)]
    pub git_revision: Option<String>,
    #[serde(default)]
    pub git_dirty: Option<bool>,
    /// The `sqb` version that published the snapshot.
    #[serde(default)]
    pub sqb_version: Option<String>,
    /// The deployment image the run is pinned to, when its location publishes one.
    #[serde(default)]
    pub image_id: Option<String>,
    pub job_key: Option<String>,
    pub kind: RunKind,
    pub origin: RunOrigin,
    pub parent_run_id: Option<Uuid>,
    pub root_run_id: Uuid,
    pub trigger_id: Option<Uuid>,
    pub trigger_name: Option<String>,
    pub tick_id: Option<Uuid>,
    pub rerun_of_run_id: Option<Uuid>,
    /// The stored actor: `principal:<id>` for a person, otherwise a system actor such as `system:scheduler`.
    pub requested_by: String,
    /// The display name of the requesting principal; never set for system actors.
    pub requester_name: Option<String>,
    pub priority: i64,
    #[serde(deserialize_with = "narrowing::frozen_rewrite_history")]
    pub rewrite_history: bool,
    pub status: RunStatus,
    pub status_reason: Option<String>,
    pub queued_at: DateTime<Utc>,
    pub launched_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub cancel_requested_at: Option<DateTime<Utc>>,
    /// Who asked to cancel the run: `principal:<id>` for a person, otherwise the actor, such as `local-control-store-owner`; null until a cancel is requested.
    #[serde(default)]
    pub cancelled_by: Option<String>,
    /// The display name of the person who cancelled the run; never set for other actors.
    #[serde(default)]
    pub canceller_name: Option<String>,
    /// The reason given with the cancel; null until a cancel is requested.
    #[serde(default)]
    pub cancel_reason: Option<String>,
    /// Whether a person forced the cancel, so its worker was killed without waiting for it to stop; the canceller and reason are then the force's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancel_forced: bool,
    /// When the last Python step the run's worker reported stopping reaches the end of its cancel grace; null unless a cancelled run's steps are running their cancel callbacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopping_until: Option<DateTime<Utc>>,
    /// The latest heartbeat the server has from the run's worker, while a worker holds the run; null before one claims it and once the run ends.
    #[serde(default)]
    pub last_heartbeat_at: Option<DateTime<Utc>>,
    pub worker_stop: Option<crate::run_core::runs::models::WorkerStop>,
    pub node_counts_json: BTreeMap<String, i64>,
    /// Error-severity audit failures the run let through; a group sums its members'.
    #[serde(default)]
    pub ignored_audit_failures: u32,
    pub last_event_storage_id: i64,
    /// How a person narrowed this run of a job, or the run it reruns, as typed; `None` when it runs the whole job.
    #[serde(default, deserialize_with = "narrowing::frozen_narrowing")]
    pub narrowing: Option<RunNarrowing>,
    /// The build-wide settings the run applies, its own then those its pinned jobs give, such as a job's warehouse; empty when it sets none.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "narrowing::frozen_settings"
    )]
    pub settings: BTreeMap<String, serde_json::Value>,
    /// The cursor window a backfill processes; `None` for every other run.
    #[serde(
        default,
        alias = "backfill_window",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "narrowing::frozen_window"
    )]
    pub window: Option<RunWindow>,
    /// Set only when listing the queue: where the run stands and what it waits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<RunQueueState>,
    /// Which attempt of its member job a group child is, once the group retried it; absent for a first attempt and for every other run.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "narrowing::frozen_member_attempt"
    )]
    pub member_attempt: Option<u8>,
    /// An ad-hoc run's command as the person typed it, as argument tokens after `sqb`; absent for every other run.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "narrowing::authored_command"
    )]
    pub command: Option<Vec<String>>,
    /// The variables the run sets, by name; `settings` leaves them out, and reads that may not show their values withhold them from `command` too.
    #[serde(default)]
    pub variables: Vec<ShownVariable>,
    /// What the run does: a build, or a clone or janitor that copies or cleans up each object as a node.
    #[serde(default, deserialize_with = "narrowing::frozen_work")]
    pub work: RunWork,
    /// Each node a claimed run waits to write while another run holds it; empty when it waits for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_for: Vec<NodeWait>,
    /// A group run's, from its group in the snapshot it pinned: `newest` when each member runs the newest version as it starts, `pinned` when all run that snapshot; null for every other run.
    #[serde(default)]
    pub version_policy: Option<VersionPolicy>,
    /// A group member's inputs built earlier in its group run on an older version that has changed since; empty when there are none.
    #[serde(default, deserialize_with = "narrowing::frozen_stale_reads")]
    pub stale_reads: Vec<StaleRead>,
    /// The jobs an ad hoc group run, a build naming jobs, runs, in the order they start; empty for every other run.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "narrowing::frozen_adhoc_jobs"
    )]
    pub adhoc_jobs: Vec<String>,
    /// A group run's: each published version a member passed over as it started, by generation; empty for every other run.
    #[serde(default)]
    pub skipped_versions: Vec<SkippedVersion>,
    /// Where a failed run failed outside any node and its error code, as its `run_failed` event says, with the run's status reason as the message; null for every other status and when its failed nodes or audits say why.
    #[serde(default)]
    pub failure: Option<RunFailureCause>,
    /// Why a run that failed, was cancelled, was skipped or was held back ended that way, from its terminal event; null for other statuses and for a failure reported by a worker of a release before codes.
    #[serde(default)]
    pub reason_code: Option<RunReasonCode>,
    /// A group member's upstream members it reads without waiting for, as each stood when it started, from its claim; empty for any other run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_waited_for: Vec<crate::run_core::group_outcomes::models::NotWaitedFor>,
}

use dagnet_server::runs::models::NodeWait;

/// A job an ad-hoc selection names: the frozen nodes it gives its settings to, and those settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PinnedJob {
    pub selection: BTreeSet<String>,
    pub settings: BTreeMap<String, serde_json::Value>,
}

/// Each published job and group's exact `kind:name` selection, each group's jobs and each job's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PublishedJobs {
    pub selections: BTreeMap<String, BTreeSet<String>>,
    pub groups: BTreeMap<String, Vec<String>>,
    pub settings: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    /// Each job's selector and exclude tokens as written, where its snapshot recorded them.
    pub written: BTreeMap<String, (Vec<String>, Vec<String>)>,
    /// Each job's and group's declaration file relative to the project, where its snapshot recorded it.
    pub files: BTreeMap<String, String>,
}

/// The `sqb build` selectors one run of a job was narrowed with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNarrowing {
    pub select: Vec<String>,
    pub exclude: Vec<String>,
}

/// What a run of one published job executes: its command, the flags it freezes, and the nodes it writes.
#[derive(Debug)]
pub(crate) struct FrozenJobInputs {
    pub(crate) command: RunCommand,
    pub(crate) settings: BTreeMap<String, serde_json::Value>,
    pub(crate) write_set: BTreeSet<String>,
}

/// What a clone or janitor run did to one relation, view or function, beside its outcome; build runs have none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeAction {
    /// Cloned without copying data, where the warehouse can.
    Cloned,
    /// Copied with its data.
    Copied,
    RecreatedView,
    RecreatedFunction,
    /// The origin target has no such relation, so nothing was copied; the node warns.
    MissingInOrigin,
    /// A relation it reads is missing in the destination, so it was not created; the node is skipped.
    MissingDependency,
    /// It reads an origin input older than the destination's, so it was not recreated and the next build recreates it; the node warns.
    StaleInput,
    Failed,
    /// Janitor: renamed into the archive schema.
    Archived,
    /// Janitor: dropped from the archive schema after its retention.
    Deleted,
    /// Janitor: dropped outright, such as an expired old-name view.
    Dropped,
    /// Janitor: recorded in the janitor's audit table only.
    Recorded,
    /// Janitor: old state history rows removed.
    Pruned,
}

impl NodeAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cloned => "cloned",
            Self::Copied => "copied",
            Self::RecreatedView => "recreated_view",
            Self::RecreatedFunction => "recreated_function",
            Self::MissingInOrigin => "missing_in_origin",
            Self::MissingDependency => "missing_dependency",
            Self::StaleInput => "stale_input",
            Self::Failed => "failed",
            Self::Archived => "archived",
            Self::Deleted => "deleted",
            Self::Dropped => "dropped",
            Self::Recorded => "recorded",
            Self::Pruned => "pruned",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeRecord {
    pub node_key: String,
    pub status: String,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    /// Rows a statement inserted, merged or deleted, as the warehouse reported them.
    pub rows_affected: Option<i64>,
    /// The rows a fully rebuilt table holds, read from the warehouse's metadata where that count is exact.
    #[serde(default)]
    pub table_rows: Option<i64>,
    /// Rows written so far while the node runs, from microbatch batches or a loader's progress.
    #[serde(default)]
    pub rows_so_far: Option<i64>,
    /// Why a node that ran changed nothing, such as `unchanged since its last build`.
    #[serde(default)]
    pub no_change_reason: Option<String>,
    /// The node's materialization in the run's snapshot, such as `table`, `incremental` or `view`.
    #[serde(default)]
    pub materialization: Option<String>,
    /// What a clone or janitor run did to the node, such as `cloned` or `missing_in_origin`; builds have none.
    #[serde(default)]
    pub action: Option<NodeAction>,
    pub error_code: Option<String>,
    /// How many warning lines the node's finish holds: up to 20 warnings, then one line counting the rest. Read their text from the node's error read, which needs view.evidence.
    #[serde(default)]
    pub warning_count: i64,
    /// For a node that failed unstarted because a provider was missing secrets, its redacted message naming the provider, variables and places looked; never other error text.
    #[serde(default)]
    pub missing_secret: Option<String>,
    pub skipped_because_of: Option<String>,
}

/// One run's nodes as a run page reads them: all of them, or those changed since the version the page holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodesRecord {
    pub run_id: Uuid,
    /// Whether `nodes` are all of the run's nodes and replace those the page holds: always in a full answer, and in a delta for a run whose nodes were set again since the page's version, which can remove some.
    pub whole: bool,
    pub nodes: Vec<RunNodeRecord>,
}

/// A run's and its member runs' nodes changed since a version, by run, oldest run first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeChanges {
    /// The version this answer brings the page to: the newest storage ID of an event that changed these runs' nodes. Pass it as `since` on the next read.
    pub version: i64,
    /// Whether this is every node of every run, which replaces all the page holds: the answer to a read without `since`, or with one that is older than the run, newer than `version` or otherwise not this run's.
    pub full: bool,
    /// Every run in a full answer; otherwise only the runs with changes.
    pub runs: Vec<RunNodesRecord>,
}

/// A run and the runs its page shows beside it (its group run, member runs, the run it reruns and its reruns), changed since a version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunFamily {
    /// The version this answer brings the page to: the newest storage ID of an event of any of these runs. Pass it as `since` on the next read.
    pub version: i64,
    /// Whether `runs` holds every run of the family: the answer to a read without `since`, or with one newer than `version`.
    pub full: bool,
    /// Every run of the family, newest first; a run the page holds that is not here is gone.
    pub run_ids: Vec<Uuid>,
    /// Newest first: every run in a full answer, otherwise each run whose version moved past `since`, and each group run or claimed run that has not ended, which change without moving it. A run waiting in the queue, or ended, changes only by its own events.
    pub runs: Vec<RunRecord>,
}

use dagnet_server::runs::models::UnreadableRun;
/// A listing of runs: those it read, and a marker for each row in the same window it couldn't read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunListing {
    /// Newest first, or the queue in claim order.
    pub runs: Vec<RunRecord>,
    /// Rows of the same window that couldn't be read, in the same order; together with `runs` they hold at most the listing's limit.
    pub unreadable: Vec<UnreadableRun>,
}

/// Recall event metadata of a run. Payloads are left out: they can carry SQL, request settings and error text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunEventRecord {
    pub storage_id: i64,
    pub event_id: String,
    pub invocation_id: String,
    pub occurred_at: String,
    pub event_type: String,
    pub severity: Option<String>,
    pub producer: Option<String>,
    pub resource_id: Option<String>,
    pub resource_kind: Option<String>,
    pub resource_name: Option<String>,
    pub resource_attempt_id: Option<String>,
    pub statement_id: Option<String>,
    pub error_type: Option<String>,
    pub error_code: Option<String>,
    pub duration_ms: Option<f64>,
    pub outcome: Option<String>,
    pub row_count: Option<i64>,
    pub affected_rows: Option<i64>,
    /// A summary of what an event names, such as a member retry, the command a worker started or why an audit was not run; never error or SQL text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// For a check's result: its name as declared, the column it is attached to, its ID and this result's, and how many rows it found; never its SQL or rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_column: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_binding_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_result_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_rows: Option<i64>,
    /// What `check_rows` counts, agreeing with it, such as `duplicated values` or `rows with a null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_rows_are: Option<String>,
    /// How many of those rows the run kept, which `view.evidence` reads; absent when it kept none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_evidence_rows: Option<i64>,
    /// Present, and true, when the result failed and its build let the failure through (`ignore_audit_failures`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_ignored: Option<bool>,
    /// For a phase of a worker's command, such as `compiled` or `planned`: what it counted, what it is about and its sub-steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_detail: Option<String>,
    /// For a run's node waits: each node it waits for and the holder, or, once a release clears them, each node it got and the run that released it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_waits: Option<Vec<NodeWait>>,
    /// For a group member's launch: each node it was told to skip because of another member, and why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_back: Option<Vec<HeldBackNode>>,
}

/// One error-severity audit failure a run or one of its current members let through; never its SQL or evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunIgnoredAuditFailure {
    /// The run that evaluated the audit: the run itself or one of its group members.
    pub run_id: Uuid,
    pub job_key: Option<String>,
    pub occurred_at: String,
    /// The check's identity, as the checks endpoints name it.
    pub binding_key: Option<String>,
    pub audit_name: String,
    pub attached_target_kind: Option<String>,
    pub attached_target_name: Option<String>,
    pub attached_column_name: Option<String>,
    pub severity: String,
    pub violation_count: Option<i64>,
}

/// A node's outcome error in one run: redacted, bounded text and the project file of the node, never its SQL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeFailure {
    pub node_key: String,
    pub error_code: Option<String>,
    /// Null when the worker reported none or the run's history has been pruned.
    pub message: Option<String>,
    /// Relative to the project root, with `/` separators; null when the run's snapshot is gone.
    pub path: Option<String>,
    /// Where a model failed, such as `staging`, `audit` or `post_hook`; null for other nodes or when not reported.
    pub phase: Option<String>,
    /// What the node warned of while it ran, such as a capped cursor window. Only the node error reads, which need view.evidence, return them; absent when there are none or the run's history has been pruned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The node in the run's UI page; null when the server has no origin.
    pub url: Option<String>,
    /// The node's output in the UI; null when the server has no origin.
    pub logs_url: Option<String>,
}

/// A node in one run of a location target, such as a group member's run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeErrorKey {
    pub run_id: Uuid,
    pub node_key: String,
}

/// Up to 100 nodes whose errors to read, from any runs of the location target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeErrorsRequest {
    pub nodes: Vec<RunNodeErrorKey>,
}

/// One node's error read: its failure, its refusal, or neither when the node is not in that run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunNodeErrorRead {
    pub run_id: Uuid,
    pub node_key: String,
    /// Null when refused or when the node is not in that run.
    pub error: Option<RunNodeFailure>,
    /// Why the person may not read this node's error; null when they may.
    pub refusal: Option<String>,
    /// The audited decision behind a refusal; null when allowed.
    pub decision_id: Option<Uuid>,
}

/// An error-severity audit failure in one run: its name, the warehouse's SQLSTATE and redacted error text, or its failing rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunAuditFailure {
    pub name: String,
    /// The node it checks; null for an end-of-build singular audit.
    pub node_key: Option<String>,
    /// The warehouse's SQLSTATE when the audit's query could not run, such as `42S02`.
    pub sqlstate: Option<String>,
    /// The warehouse's error when the query could not run, redacted and bounded like a node's.
    pub message: Option<String>,
    /// The rows that failed it, when its query ran.
    pub failing_rows: Option<i64>,
}

/// What started a run: a schedule or sensor by name, or a person or service account (`api`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunTrigger {
    pub kind: RunTriggerKind,
    /// The schedule's or sensor's name; null for manual and API runs.
    pub name: Option<String>,
    /// Who asked for a manual or API run, by display name.
    pub person: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunTriggerKind {
    Schedule,
    Sensor,
    Manual,
    Api,
}

/// Where a run failed outside any node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunFailurePhase {
    /// The launcher could not start a worker.
    Launch,
    /// A worker was started but never reported starting the run.
    WorkerStart,
    /// The worker failed loading the project, before compiling it.
    Load,
    /// The worker failed compiling, inspecting the warehouse or planning.
    Planning,
    /// The worker failed while building, outside any node.
    Build,
}

/// Why a run failed outside any node: where, the error's type or code, its redacted, bounded text, and what its error advised doing about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunFailureCause {
    pub phase: RunFailurePhase,
    pub code: Option<String>,
    pub message: Option<String>,
    pub help: Option<String>,
}

/// One build attempt of a node by a run in this target; the same metadata as the run's node list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeRunRecord {
    pub run_id: Uuid,
    pub job_key: Option<String>,
    pub queued_at: DateTime<Utc>,
    pub status: String,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub rows_affected: Option<i64>,
    /// Rows in a table the build rebuilt, counted after it; None for other builds.
    pub table_rows: Option<i64>,
    pub error_code: Option<String>,
    pub skipped_because_of: Option<String>,
}

/// The database owns the claim before a launcher sees the pinned request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunClaim {
    pub claim_id: Uuid,
    pub request: RunRequest,
    /// The job key of the group this run is a member of; recovery listings leave it unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_group_key: Option<String>,
}

/// Workers compile locally and compare against this immutable snapshot, not the current deploy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunExecution {
    pub claim: RunClaim,
    pub environment_hash: String,
    pub sqb_version: String,
    pub node_hashes: BTreeMap<String, String>,
    /// The discovered sets the run's snapshot saved, which the worker compiles from.
    #[schema(value_type = Object)]
    pub discovered: DiscoveredSets,
    /// Nodes other runs still hold, left out when none so older workers still read the execution.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub waiting_nodes: BTreeSet<String>,
    /// Ended runs whose statements may still write nodes this run holds and hasn't started; it stops each before writing them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takeovers: Vec<crate::run_core::runs::models::Takeover>,
    /// How the nodes of the group's upstream members ended, every one of which has, which this run's build decides its own nodes from; left out when they all succeeded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstream_outcomes: Vec<UpstreamOutcome>,
    /// A job run's `select` as the run's snapshot recorded it, which decides the functions that take the job's settings; absent for other runs and older snapshots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_select: Option<String>,
    /// A job run's `exclude` as the run's snapshot recorded it, if the job has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_exclude: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExecutionMetadata {
    pub(crate) request_json: RunRequest,
    pub(crate) environment_hash: String,
    pub(crate) sqb_version: String,
}

use dagnet_server::runs::models::RunOutcome;

/// This is a server-owned instruction, not an arbitrary status supplied by a worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunChange {
    Launched {
        container_id: Option<String>,
    },
    /// A failed launch response is not physical evidence that the worker has stopped.
    LaunchFailed {
        code: String,
    },
    /// The launcher's container API didn't answer, so the run keeps its claim and launches again: `attempt` of `max_attempts` comes next.
    LaunchRetrying {
        attempt: u32,
        max_attempts: u32,
        reason: String,
    },
    /// The worker's launch stopped before its container started, as when the scheduler lost its lease or the server stopped between the claim and the launch, so the run keeps its claim and launches again under a new credential: `attempt` of `max_attempts` comes next.
    LaunchInterrupted {
        attempt: u32,
        max_attempts: u32,
    },
    Started,
    NodeStarted {
        node_key: String,
    },
    /// Rows a running node has written so far; a worker sends at most one every few seconds per node.
    NodeProgress {
        node_key: String,
        rows_so_far: i64,
    },
    /// A line a node logged with `ctx.log`; a worker sends at most a few hundred per node.
    NodeLog {
        node_key: String,
        level: NodeLogLevel,
        message: String,
    },
    /// A Python step's run was cancelled, or its worker lost the server, and its cancel callbacks are running; the worker may take `grace_seconds` to stop it, within the server's `max_cancel_grace`.
    NodeStopping {
        node_key: String,
        grace_seconds: u32,
    },
    NodeFinished {
        node_key: String,
        outcome: NodeOutcome,
        rows_affected: Option<i64>,
        /// The rows a fully rebuilt table holds, where the warehouse's metadata count is exact.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        table_rows: Option<i64>,
        /// Why a node that ran changed nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        no_change_reason: Option<String>,
        error_code: Option<String>,
        skipped_because_of: Option<String>,
        /// Redacted and bounded on the way in, whoever sends it; absent from older workers.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "crate::run_core::runs::_helpers::lifecycle::error_text::bounded_error_text"
        )]
        error_message: Option<String>,
        /// Where a failed model failed, such as `staging` or `post_hook`; a short lowercase token or absent.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "crate::run_core::runs::_helpers::lifecycle::error_text::failure_phase"
        )]
        phase: Option<String>,
        /// What a clone or janitor run did to the node; builds send none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<NodeAction>,
        /// What the node warned of while it ran, such as a capped cursor window; redacted and bounded on the way in. A worker sends it only to a server whose execution says it accepts it.
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "crate::run_core::runs::_helpers::lifecycle::error_text::node_warnings"
        )]
        warnings: Vec<String>,
        /// Whether the node skipped softly: one that is not a load kept what it last produced, so a reader in another member may still run, and a load is the root of what it holds back, as in one build. A worker sends it only to a server whose execution says it accepts it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        soft_skip: bool,
    },
    /// The nodes the build holds back because of how nodes of upstream members ended; sent once, before any of them is reported.
    NodesHeldBack {
        held_back: Vec<HeldBackNode>,
    },
    /// Observational attached-check facts never expand the frozen execution selection.
    CheckStarted {
        node_key: String,
    },
    CheckFinished {
        node_key: String,
        outcome: NodeOutcome,
    },
    /// A run with variables compiles them on the worker; this records each run node's resulting hash.
    Compiled {
        node_hashes: BTreeMap<String, String>,
    },
    /// A clone's or janitor's plan is ready and these are its nodes, which become the run's: a clone's selected nodes outside its plan leave the run, and a janitor's objects join it. Sent once, before any of them starts.
    Planned {
        node_keys: BTreeSet<String>,
    },
    Unresponsive,
    Recovered,
    CancelRequested {
        actor: String,
        #[serde(default)]
        reason: String,
    },
    /// A person forces a cancel already in progress: the server kills the run's worker now rather than after its grace period, and releases its claims only once it has exited.
    ForceCancelRequested {
        actor: String,
        #[serde(default)]
        reason: String,
    },
    /// The server confirmed the run's worker stopped or vanished without finishing it; each node it was still building fails with the lost-worker code and this as its record. Only the scheduler publishes it, just before `Finished`.
    WorkerLost {
        /// The claim the worker held, its identity on the server.
        worker_id: Uuid,
        /// The last heartbeat the server had from it; `None` when none arrived.
        last_heartbeat_at: Option<DateTime<Utc>>,
        exit_code: Option<i64>,
    },
    /// The server signalled the run's worker to stop, giving it `grace_seconds` after `terminate` before it kills it.
    WorkerSignalled {
        signal: dagnet_server::worker::models::WorkerSignal,
        at: DateTime<Utc>,
        grace_seconds: u32,
    },
    Finished {
        outcome: RunOutcome,
        reason: String,
        /// Why the run didn't succeed; sent only to a server whose execution says it accepts codes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason_code: Option<RunReasonCode>,
        exit_code: Option<i64>,
        #[serde(default, deserialize_with = "bounded_error_text")]
        help: Option<String>,
    },
    /// Nodes whose write claims the run gives up: each has ended, as has every node of the run reading it.
    ClaimsReleased {
        node_keys: BTreeSet<String>,
    },
    /// How many error-severity audit failures a build let through; sent just before `Finished`.
    AuditFailuresIgnored {
        count: u32,
    },
    /// The warehouse user the worker connected as, which a run taking over its nodes looks for its statements under; sent once, before any node starts.
    WarehouseUser {
        #[serde(
            deserialize_with = "crate::run_core::runs::_helpers::lifecycle::error_text::bounded_text"
        )]
        user: String,
    },
    /// How many statements the run has sent without its tag, after the warehouse rejected the tag; sent again as the count grows.
    UntaggedStatements {
        count: u32,
    },
    /// When the warehouse itself stops every statement the run sends, so a run taking over its nodes after it is lost needn't wait longer; sent once, before any node starts, only where the warehouse enforces the run's `max_duration`.
    WarehouseDeadline {
        at: DateTime<Utc>,
    },
    /// A person confirmed this lost run's warehouse statements stopped, clearing `node_keys`, which it had blocked; recorded on the lost run after it ended.
    StatementsConfirmedStopped {
        actor: String,
        from: ConfirmedFrom,
        #[serde(
            deserialize_with = "crate::run_core::runs::_helpers::lifecycle::error_text::bounded_text"
        )]
        reason: String,
        node_keys: BTreeSet<String>,
    },
    /// The run wrote nodes lost run `lost_run_id` may still write, without its statements confirmed stopped, because the block had reached its age limit at `cleared_at`.
    LostRunBlockCleared {
        lost_run_id: Uuid,
        node_keys: BTreeSet<String>,
        cleared_at: DateTime<Utc>,
    },
    /// What each lifecycle event sink delivered, counted when the worker's command closed; sent before `Finished`.
    SinkDeliveries {
        sinks: Vec<SinkDelivery>,
        /// Each sink provider whose teardown raised, such as `'kafka' (KafkaProducer) raised KafkaException`.
        #[serde(default)]
        teardown_failures: Vec<String>,
    },
}

/// One lifecycle event sink's deliveries in a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SinkDelivery {
    pub name: String,
    pub accepted: u64,
    pub delivered: u64,
    /// Events the sink never got: its queue was full or it was too slow.
    pub dropped: u64,
    /// Events the sink raised on.
    pub failed: u64,
}

impl RunChange {
    /// The warnings a node's finishing fact reports; none for any other change.
    pub(crate) fn node_warnings(&self) -> Vec<String> {
        match self {
            Self::NodeFinished { warnings, .. } => warnings.clone(),
            _ => Vec::new(),
        }
    }
}

impl crate::run_core::runs::types::RunChangeKind for RunChange {
    fn view(&self) -> crate::run_core::runs::models::ChangeView<'_> {
        use crate::run_core::runs::models::{ChangeView, FinishedNodeView};
        match self {
            Self::Launched { container_id } => ChangeView::Launched {
                container_id: container_id.as_deref(),
            },
            Self::LaunchFailed { code } => ChangeView::LaunchFailed { code },
            Self::LaunchRetrying { .. } => ChangeView::LaunchRetrying,
            Self::LaunchInterrupted { .. } => ChangeView::LaunchInterrupted,
            Self::Started => ChangeView::Started,
            Self::NodeStarted { node_key } => ChangeView::NodeStarted { node_key },
            Self::NodeProgress {
                node_key,
                rows_so_far,
            } => ChangeView::NodeProgress {
                node_key,
                rows_so_far: *rows_so_far,
            },
            Self::NodeLog {
                node_key,
                level,
                message,
            } => ChangeView::NodeLog {
                node_key,
                level: *level,
                message,
            },
            Self::NodeStopping {
                node_key,
                grace_seconds,
            } => ChangeView::NodeStopping {
                node_key,
                grace_seconds: *grace_seconds,
            },
            Self::NodeFinished {
                node_key,
                outcome,
                rows_affected,
                table_rows,
                no_change_reason,
                error_code,
                skipped_because_of,
                action,
                warnings,
                soft_skip,
                ..
            } => ChangeView::NodeFinished(FinishedNodeView {
                node_key,
                outcome: *outcome,
                rows_affected: *rows_affected,
                table_rows: *table_rows,
                no_change_reason: no_change_reason.as_deref(),
                error_code: error_code.as_deref(),
                skipped_because_of: skipped_because_of.as_deref(),
                action: action.map(NodeAction::as_str),
                warning_count: warnings.len(),
                soft_skip: *soft_skip,
            }),
            Self::NodesHeldBack { .. } => ChangeView::NodesHeldBack,
            Self::CheckStarted { node_key } => ChangeView::CheckStarted { node_key },
            Self::CheckFinished { node_key, outcome } => ChangeView::CheckFinished {
                node_key,
                outcome: *outcome,
            },
            Self::Compiled { .. } => ChangeView::Compiled,
            Self::Planned { node_keys } => ChangeView::Planned { node_keys },
            Self::Unresponsive => ChangeView::Unresponsive,
            Self::Recovered => ChangeView::Recovered,
            Self::CancelRequested { actor, reason } => {
                ChangeView::CancelRequested { actor, reason }
            }
            Self::ForceCancelRequested { actor, reason } => {
                ChangeView::ForceCancelRequested { actor, reason }
            }
            Self::WorkerLost { worker_id, .. } => ChangeView::WorkerLost {
                worker_id: *worker_id,
            },
            Self::WorkerSignalled {
                signal,
                at,
                grace_seconds,
            } => ChangeView::WorkerSignalled {
                signal: *signal,
                at: *at,
                grace_seconds: *grace_seconds,
            },
            Self::Finished {
                outcome,
                reason,
                reason_code,
                exit_code,
                help,
            } => ChangeView::Finished {
                outcome: *outcome,
                reason,
                reason_code: *reason_code,
                exit_code: *exit_code,
                help: help.as_deref(),
            },
            Self::ClaimsReleased { node_keys } => ChangeView::ClaimsReleased { node_keys },
            Self::AuditFailuresIgnored { count } => {
                ChangeView::AuditFailuresIgnored { count: *count }
            }
            Self::StatementsConfirmedStopped { node_keys, .. } => {
                ChangeView::StatementsConfirmedStopped { node_keys }
            }
            Self::LostRunBlockCleared { .. } => ChangeView::LostRunBlockCleared,
            Self::WarehouseUser { user } => ChangeView::WarehouseUser { user },
            Self::UntaggedStatements { count } => ChangeView::UntaggedStatements { count: *count },
            Self::WarehouseDeadline { at } => ChangeView::WarehouseDeadline { at: *at },
            Self::SinkDeliveries { .. } => ChangeView::Report,
        }
    }

    /// Work inside the run moved on, leaving the run's own status as it was.
    fn is_progress(&self) -> bool {
        matches!(
            self,
            Self::NodeStarted { .. }
                | Self::NodeProgress { .. }
                | Self::NodeLog { .. }
                | Self::NodeStopping { .. }
                | Self::NodeFinished { .. }
                | Self::CheckStarted { .. }
                | Self::CheckFinished { .. }
                | Self::Compiled { .. }
                | Self::Planned { .. }
                | Self::ClaimsReleased { .. }
                | Self::AuditFailuresIgnored { .. }
                | Self::WarehouseUser { .. }
                | Self::UntaggedStatements { .. }
                | Self::WarehouseDeadline { .. }
                | Self::LostRunBlockCleared { .. }
                | Self::SinkDeliveries { .. }
                | Self::NodesHeldBack { .. }
        )
    }

    fn event_type(&self) -> &'static str {
        match self {
            Self::Launched { .. } => RUN_LAUNCHED_EVENT,
            Self::LaunchFailed { .. } => "run_launch_failed",
            Self::LaunchRetrying { .. } => "run_launch_retrying",
            Self::LaunchInterrupted { .. } => "run_launch_interrupted",
            Self::Started => "run_started",
            Self::NodeStarted { .. } => "run_node_started",
            Self::NodeProgress { .. } => "run_node_progress",
            Self::NodeLog { .. } => "run_node_log",
            Self::NodeStopping { .. } => NODE_STOPPING_EVENT,
            Self::NodeFinished { .. } => "run_node_finished",
            Self::CheckStarted { .. } => "run_check_started",
            Self::CheckFinished { .. } => "run_check_finished",
            Self::Compiled { .. } => "run_compiled",
            Self::Planned { .. } => "run_planned",
            Self::Unresponsive => "run_unresponsive",
            Self::Recovered => "run_recovered",
            Self::CancelRequested { .. } => CANCEL_REQUESTED_EVENT,
            Self::ForceCancelRequested { .. } => FORCE_CANCEL_REQUESTED_EVENT,
            Self::WorkerLost { .. } => "run_worker_lost",
            Self::WorkerSignalled { .. } => {
                crate::run_core::runs::constants::WORKER_SIGNALLED_EVENT
            }
            Self::Finished { .. } => RUN_TERMINATED_EVENT,
            Self::ClaimsReleased { .. } => "run_claims_released",
            Self::AuditFailuresIgnored { .. } => "run_audit_failures_ignored",
            Self::WarehouseUser { .. } => WAREHOUSE_USER_EVENT,
            Self::UntaggedStatements { .. } => UNTAGGED_STATEMENTS_EVENT,
            Self::WarehouseDeadline { .. } => WAREHOUSE_DEADLINE_EVENT,
            Self::LostRunBlockCleared { .. } => LOST_RUN_BLOCK_CLEARED_EVENT,
            Self::StatementsConfirmedStopped { .. } => STATEMENTS_CONFIRMED_STOPPED_EVENT,
            Self::SinkDeliveries { .. } => SINK_DELIVERIES_EVENT,
            Self::NodesHeldBack { .. } => NODES_HELD_BACK_EVENT,
        }
    }

    /// The change a stored fact's payload holds; none when the fact is gone, such as after its history was pruned.
    fn stored(
        payload: &serde_json::Value,
    ) -> Result<Option<Self>, dagnet_store::store::errors::ControlError> {
        if payload.is_null() {
            return Ok(None);
        }
        serde_json::from_value::<RunChangeRequest>(payload["change"].clone())
            .map(|request| Some(request.change))
            .map_err(|error| dagnet_store::store::errors::ControlError::Invalid(error.to_string()))
    }

    /// The failure and warnings a node's finishing fact reports; neither for any other change.
    fn node_report(self) -> crate::run_core::runs::types::NodeReport {
        let warnings: Vec<String> = self.node_warnings();
        (self.node_failure(), warnings)
    }

    /// The error text and failure phase a node's finishing fact gives it: what its worker reported, or which lost worker it was building on and when the server last heard from that worker.
    fn node_failure(self) -> crate::run_core::runs::types::NodeFailure {
        match self {
            Self::NodeFinished {
                error_message,
                phase,
                ..
            } => (error_message, phase),
            Self::WorkerLost {
                worker_id,
                last_heartbeat_at,
                exit_code,
            } => {
                let ended: String = exit_code.map_or_else(
                    || "stopped or vanished".to_owned(),
                    |code| format!("exited with code {code}"),
                );
                let heard: String = last_heartbeat_at.map_or_else(
                    || "no heartbeat from it reached the server".to_owned(),
                    |at| {
                        format!(
                            "its last heartbeat reached the server at {}",
                            at.format("%Y-%m-%d %H:%M:%S UTC")
                        )
                    },
                );
                (
                    Some(format!(
                        "Worker lost while building this node: worker {worker_id} {ended} before finishing it; {heard}"
                    )),
                    None,
                )
            }
            _ => (None, None),
        }
    }

    /// The node or check the change is about, keyed `<kind>:<name>`.
    fn node_key(&self) -> Option<&str> {
        match self {
            Self::NodeStarted { node_key }
            | Self::NodeProgress { node_key, .. }
            | Self::NodeLog { node_key, .. }
            | Self::NodeFinished { node_key, .. }
            | Self::CheckStarted { node_key }
            | Self::CheckFinished { node_key, .. } => Some(node_key),
            _ => None,
        }
    }

    fn finished_node(&self) -> Option<(&str, NodeOutcome)> {
        match self {
            Self::NodeFinished {
                node_key, outcome, ..
            }
            | Self::CheckFinished { node_key, outcome } => Some((node_key, *outcome)),
            _ => None,
        }
    }
    fn node_ended(end: crate::run_core::runs::models::NodeEnd) -> Self {
        Self::NodeFinished {
            node_key: end.node_key,
            outcome: end.outcome,
            rows_affected: end.rows_affected,
            table_rows: end.table_rows,
            no_change_reason: end.no_change_reason,
            error_code: end.error_code,
            skipped_because_of: end.skipped_because_of,
            error_message: end.error_message,
            phase: end.phase,
            action: None,
            warnings: Vec::new(),
            soft_skip: false,
        }
    }
    fn cancel_requested(actor: String, reason: String) -> Self {
        Self::CancelRequested { actor, reason }
    }
    fn started() -> Self {
        Self::Started
    }
    fn audit_failures_ignored(count: u32) -> Self {
        Self::AuditFailuresIgnored { count }
    }
    fn unresponsive() -> Self {
        Self::Unresponsive
    }
    fn recovered() -> Self {
        Self::Recovered
    }
    fn force_cancel_requested(actor: String, reason: String) -> Self {
        Self::ForceCancelRequested { actor, reason }
    }
    fn statements_confirmed_stopped(
        actor: String,
        from: crate::run_core::lost_runs::models::ConfirmedFrom,
        reason: String,
        node_keys: BTreeSet<String>,
    ) -> Self {
        Self::StatementsConfirmedStopped {
            actor,
            from,
            reason,
            node_keys,
        }
    }
    fn run_ended(outcome: RunOutcome, reason: String, reason_code: Option<RunReasonCode>) -> Self {
        Self::Finished {
            outcome,
            reason,
            reason_code,
            exit_code: None,
            help: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RunChangeRequest {
    pub event_id: Uuid,
    pub run_id: Uuid,
    pub claim_id: Option<Uuid>,
    pub change: RunChange,
}

impl crate::run_core::runs::types::ChangeRequestFields for RunChangeRequest {
    type Change = RunChange;
    fn event_id(&self) -> Uuid {
        self.event_id
    }
    fn run_id(&self) -> Uuid {
        self.run_id
    }
    fn claim_id(&self) -> Option<Uuid> {
        self.claim_id
    }
    fn change(&self) -> &RunChange {
        &self.change
    }
    fn server_change(
        event_id: Uuid,
        (run_id, claim_id): (Uuid, Option<Uuid>),
        change: RunChange,
    ) -> Self {
        Self {
            event_id,
            run_id,
            claim_id,
            change,
        }
    }
}

pub(crate) type JobGroupContext = crate::run_core::runs::models::JobGroupContext<SqlRunHost>;

#[derive(Debug, Deserialize)]
pub(crate) struct ClaimMetadata {
    pub(crate) claimed_at: DateTime<Utc>,
    pub(crate) sqb_version: String,
}

/// A person's command as argument tokens after `sqb`, never shell text; selectors resolve on the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdhocRunRequest {
    /// A new random (UUID v4) or time-ordered (UUID v7) ID; name-based (v5) IDs are refused as the server derives those.
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub command: Vec<String>,
    pub reason: String,
    pub priority: i64,
}

/// A dry run of a command; nothing is queued or audited.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdhocCheckRequest {
    pub location_id: Uuid,
    pub target: String,
    pub command: Vec<String>,
    pub priority: i64,
}

/// One SQL resource or Python node selectors resolve over: its `kind:name` key, upstream keys, tags, file folder and a source's loader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannerResource {
    pub key: String,
    pub deps: Vec<String>,
    pub tags: Vec<String>,
    pub folder: Option<String>,
    pub loader: Option<String>,
}

/// A parsed command: its verb, the exact node keys it selects and the flags it sets, by parser destination.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandPlan {
    pub verb: String,
    pub selection: BTreeSet<String>,
    pub settings: BTreeMap<String, serde_json::Value>,
    /// The jobs a build's selection names, each pinned to the frozen nodes that take its settings.
    pub jobs: BTreeMap<String, PinnedJob>,
    /// The build-wide settings those jobs give where the command line is silent; they decide the write set.
    pub job_settings: BTreeMap<String, serde_json::Value>,
    /// Whether the cursor window in `settings` came from the past run the command selects from.
    pub inherited_window: bool,
    /// The sink keys of `selection` the command names itself, rather than through their models.
    pub named_sinks: BTreeSet<String>,
}

/// How an ad-hoc build fits a rerun of the runs its selectors name, which decides whether `run.rerun` authorizes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RerunFit {
    /// It names no past run: an ad-hoc build under `run.adhoc`.
    NotRerun,
    /// It reruns within the runs it names, under `run.rerun`.
    Within,
    /// It names runs but goes beyond them, so it needs `run.adhoc`, and this says how.
    Beyond(String),
}

/// One permission the run needs and whether the person holds it on every resolved node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AdhocPermission {
    pub action: Action,
    pub allowed: bool,
    /// Why it is refused, as the launch would report it.
    pub reason: Option<String>,
}

/// What launching the command would run and whether this person may launch it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AdhocCheck {
    pub snapshot_id: Option<Uuid>,
    pub verb: Option<String>,
    pub selection: Vec<String>,
    pub write_set: Vec<String>,
    /// The settings the launch would apply other than its variables, which `variables` shows.
    pub settings: BTreeMap<String, serde_json::Value>,
    /// The variables the launch would set, by name.
    #[serde(default)]
    pub variables: Vec<ShownVariable>,
    pub permissions: Vec<AdhocPermission>,
    /// Why the command cannot run regardless of permissions, such as a refused flag or an unknown selector.
    pub error: Option<String>,
    /// The word of the command `error` comes from, when one word causes it.
    #[serde(default)]
    pub error_location: Option<CommandLocation>,
    pub launchable: bool,
    /// The runs the selection names that are still under way, whose `failed:` and `skipped:` take only what ended before the request.
    #[serde(default)]
    pub still_running: Vec<RunSoFar>,
    /// What a clone or janitor check could not know offline, in one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A run a selection names that is still under way: the launch freezes what it had failed and skipped by then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunSoFar {
    /// The run's ID as the selection wrote it.
    pub run: String,
    /// Its nodes and audits that had failed, which `failed:` takes.
    pub failed: usize,
    /// Its nodes those failures block: skipped, or still to run but never to be built because of them; `skipped:` takes them.
    pub skipped: usize,
}

/// A person's change to the run queue: a published job, a command the planner resolves on the server, or a cancellation.
pub enum PersonRunRequest<'a> {
    Job(&'a dyn CommandPlanner, &'a JobRunRequest),
    Adhoc(&'a dyn CommandPlanner, &'a AdhocRunRequest),
    Cancel(&'a crate::run_core::runs::models::CancelRunRequest),
}

/// Installation configuration: how long a finished run keeps its worker log, by age and by the number of newer finished runs in its location target, whichever comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunLogRetention {
    days: u16,
    count: u16,
}

impl RunLogRetention {
    pub fn new(days: u16, count: u16) -> Result<Self, dagnet_store::store::errors::ControlError> {
        if days == 0 || count == 0 {
            return Err(dagnet_store::store::errors::ControlError::Invalid(
                "run log retention must keep at least one day and one run".into(),
            ));
        }
        Ok(Self { days, count })
    }

    pub(crate) fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::TimeDelta::days(i64::from(self.days))
    }

    #[must_use]
    pub const fn days(self) -> u16 {
        self.days
    }

    #[must_use]
    pub const fn count(self) -> u16 {
        self.count
    }
}

impl Default for RunLogRetention {
    fn default() -> Self {
        Self {
            days: crate::runs::constants::DEFAULT_RUN_LOG_RETENTION_DAYS,
            count: crate::runs::constants::DEFAULT_RUN_LOG_RETENTION_COUNT,
        }
    }
}

/// A selection to evaluate, as typed: `select` and `exclude` each hold space-separated selectors, as `sqb build -s … --exclude …` takes them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionQuery {
    #[serde(default)]
    pub select: String,
    #[serde(default)]
    pub exclude: String,
    /// How many sorted keys to skip.
    pub offset: Option<u32>,
    /// Page size; defaults to 1,000, clamped to 1..10,000.
    pub limit: Option<u32>,
}

/// The nodes `sqb build --select … --exclude …` selects in the current publication, or why it refuses the selectors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionEvaluation {
    /// The publication evaluated; `None` before the first one.
    pub snapshot_id: Option<Uuid>,
    /// Every selected node and audit, across all pages.
    pub count: u64,
    /// How many of them are audits, keyed `audit:<name>[:…]`.
    #[serde(default)]
    pub audits: u64,
    /// One page of the selected `kind:name` keys, sorted.
    pub keys: Vec<String>,
    /// The offset of the next page, when there is one.
    pub next_offset: Option<u32>,
    pub error: Option<SelectionProblem>,
}

/// A past run's results as node keys, for `run:`, `failed:` and `skipped:`; failed audits are `audit:<name>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PastRunResults {
    /// The run the typed ID names.
    pub run_id: Uuid,
    /// Every node the run selected.
    pub selected: BTreeSet<String>,
    /// Its failed, cancelled and never-reached nodes, and its failed audits.
    pub failed: BTreeSet<String>,
    /// The nodes it skipped because something they depend on failed; for a run still under way, also those its failures keep it from building.
    pub skipped: BTreeSet<String>,
    /// For a group run, the member jobs whose builds failed each failed audit, by `audit:<name>`; a rerun of the group runs each audit in those members.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub audit_jobs: BTreeMap<String, BTreeSet<String>>,
    /// The settings the run was launched with, by name, as its request froze them with its cursor window in place of any cursor flags; a command selecting from the run starts from them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
}

/// The past runs to read for a command's `run:`, `failed:` and `skipped:` selectors.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PastRunsQuery {
    /// Comma-separated run IDs, full or a unique prefix of at least 8 characters.
    #[serde(default)]
    pub ids: String,
}

/// The past runs read, or why one can't be: too short, unknown or ambiguous.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PastRunsRead {
    /// Each run by the ID as given; empty when `error` is set.
    pub runs: crate::runs::types::PastRuns,
    pub error: Option<String>,
}

/// Why `sqb` refuses a selection, where, and what might have been meant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionProblem {
    /// The selector error code, such as `S007`; `None` when the selection as a whole is refused.
    pub code: Option<String>,
    pub message: String,
    /// `sqb`'s own help line, such as "did you mean 'orders'?".
    pub help: Option<String>,
    /// The selector token the error comes from, when one token causes it.
    pub location: Option<SelectionLocation>,
    /// Replacements for that whole token, closest first.
    pub suggestions: Vec<String>,
    /// The comma part of that token `sqb` refused, when it names one selector value.
    pub refused: Option<SelectionRefusal>,
}

/// One refused comma part: its exact text and position in the token, its selector type and value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionRefusal {
    /// The part as typed, such as `+tag:finanse`.
    pub part: String,
    /// Which comma part of the token it is, from 0.
    pub index: u32,
    /// `tag`, `path`, `job`, `source`, `seed`, `kind`, `test`, `name`, `glob`, or a Python node type such as `asset`.
    #[serde(rename = "type")]
    pub selector_type: String,
    /// The value the part names, without its type prefix or `+` markers, such as `finanse`.
    pub value: String,
}

/// One selector token in the request's `select` or `exclude` text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionLocation {
    pub field: SelectionField,
    pub token: String,
    /// Where the token starts and ends in its field, in UTF-16 code units, as JavaScript indexes strings.
    pub start: u32,
    pub end: u32,
}

/// The word of a command a refusal comes from: its index in the command, the verb first, and the refused range of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CommandLocation {
    pub word: u32,
    /// The word as sent.
    pub token: String,
    /// Where the refused part starts and ends in the word, in UTF-16 code units, as JavaScript indexes strings.
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionField {
    Select,
    Exclude,
}

/// The values each selector type takes in the current publication, with how many nodes each one selects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionVocabulary {
    /// The publication described; `None` before the first one.
    pub snapshot_id: Option<Uuid>,
    /// `tag:` values: the SQL resources and Python nodes with each tag.
    pub tags: Vec<VocabularyEntry>,
    /// `path:` folders such as `models/staging`: the nodes below each, at any depth.
    pub paths: Vec<VocabularyEntry>,
    /// `job:` names: the nodes each job selects.
    pub jobs: Vec<VocabularyEntry>,
    /// `job_group:` names: the nodes each job group's member jobs select.
    #[serde(default)]
    pub job_groups: Vec<VocabularyEntry>,
    /// `jobpath:` folders below `orchestration/jobs`: the nodes the jobs declared below each select, at any depth.
    pub job_paths: Vec<VocabularyEntry>,
    /// `source:` names, one node each.
    pub sources: Vec<VocabularyEntry>,
    /// `seed:` names, one node each.
    pub seeds: Vec<VocabularyEntry>,
    /// `kind:` values: the nodes of each kind.
    pub kinds: Vec<VocabularyEntry>,
    /// `audit:` names: the audits each name selects, one per target it is attached to.
    #[serde(default)]
    pub audits: Vec<VocabularyEntry>,
}

/// One selector value and the number of nodes it selects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct VocabularyEntry {
    pub value: String,
    pub count: u64,
}

/// The nodes a selection picks in the current publication, as a person may view them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewedSelection {
    /// The publication evaluated; None before the first one.
    pub snapshot_id: Option<Uuid>,
    /// Every picked key; None for an empty selection, which is every node.
    pub keys: Option<std::collections::BTreeSet<String>>,
    /// Why `sqb` refuses the selection; then no key is picked.
    pub error: Option<SelectionProblem>,
}

/// A worker's queued changes in the order it made them, sent together.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RunChangeBatch {
    pub changes: Vec<RunChangeRequest>,
}

/// For each change of a batch, in order, whether it was new rather than a retry already stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunChangeBatchReceipt {
    pub applied: Vec<bool>,
}

/// A person's command or job run to plan on the location: a command is frozen like an ad-hoc run, a job like its launch.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanRequest {
    pub request_id: Uuid,
    /// The command to plan; empty when `job` names a job run instead.
    #[serde(default)]
    pub command: Vec<String>,
    /// Plan again instead of returning the plan the location kept for the same request.
    pub fresh: bool,
    /// A job's run to plan, frozen as launching the job freezes it, so the plan previews what the launch starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<PlanJob>,
}

/// The plan a request is answered by: a new one, or the requester's unfinished plan of the same command, which it follows instead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PlanAccepted {
    /// Whether the request queued a new plan; false when it follows the plan it names, or repeats an earlier request.
    pub applied: bool,
    /// The plan to read the result of.
    pub request_id: Uuid,
}

/// The job run a plan previews: the job and what a launch of it narrows it to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanJob {
    pub job_key: String,
    /// Narrow the job with `sqb build` selectors, as a launch does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub select: Vec<String>,
    /// Leave nodes out of the job with `sqb build` selectors, as a launch does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

impl dagnet_server::runs::types::AdmissionRequest for RunRequest {
    fn ready_at(&self, now: DateTime<Utc>) -> bool {
        self.due(now)
    }
    fn admission(&self) -> dagnet_server::runs::models::Admission<'_> {
        dagnet_server::runs::models::Admission {
            run_id: self.run_id,
            location_id: self.location_id,
            target: &self.target,
            parent_run_id: self.parent_run_id,
            priority: self.priority,
            snapshot_id: self.snapshot_id,
            group: self.kind == RunKind::JobGroup,
            exclusive_job: self
                .job_key
                .as_deref()
                .filter(|_| self.origin != RunOrigin::Rerun),
            pools: &self.pools,
            write_set: &self.write_set,
        }
    }
}

impl dagnet_server::runs::types::FamilyMember for RunRecord {
    fn run_id(&self) -> Uuid {
        self.run_id
    }
    fn version(&self) -> i64 {
        self.last_event_storage_id
    }
    fn status(&self) -> RunStatus {
        self.status
    }
    fn is_group(&self) -> bool {
        self.kind == RunKind::JobGroup
    }
}

impl dagnet_server::runs::types::RerunExecution for RunRequest {
    fn job_key(&self) -> Option<&str> {
        self.job_key.as_deref()
    }
}

impl dagnet_server::runs::types::WorkerClaim for RunClaim {
    type Request = RunRequest;
    fn claimed(claim_id: Uuid, request: RunRequest, job_group_key: Option<String>) -> Self {
        Self {
            claim_id,
            request,
            job_group_key,
        }
    }
    fn claim_id(&self) -> Uuid {
        self.claim_id
    }
    fn request(&self) -> &RunRequest {
        &self.request
    }
}

impl dagnet_server::runs::types::StopEvent for RunChangeRequest {
    fn cancellation(self) -> Option<(Uuid, (String, String, bool))> {
        match self.change {
            RunChange::CancelRequested { actor, reason } => {
                Some((self.run_id, (actor, reason, false)))
            }
            RunChange::ForceCancelRequested { actor, reason } => {
                Some((self.run_id, (actor, reason, true)))
            }
            _ => None,
        }
    }
    fn stopping(self) -> Option<(String, u32)> {
        match self.change {
            RunChange::NodeStopping {
                node_key,
                grace_seconds,
            } => Some((node_key, grace_seconds)),
            _ => None,
        }
    }
}

impl crate::run_core::runs::types::RunRecordFields for RunRecord {
    fn run_id(&self) -> Uuid {
        self.run_id
    }

    fn cancel_requested(&self) -> bool {
        self.cancel_requested_at.is_some()
    }

    fn set_cancellation(
        &mut self,
        stopping_until: Option<DateTime<Utc>>,
        cancellation: Option<dagnet_server::runs::models::Cancellation>,
    ) {
        self.stopping_until = stopping_until;
        if let Some(cancellation) = cancellation {
            self.cancelled_by = Some(cancellation.actor);
            self.canceller_name = cancellation.name;
            self.cancel_reason = Some(cancellation.reason);
            self.cancel_forced = cancellation.forced;
        }
    }

    fn kind(&self) -> RunKind {
        self.kind
    }

    fn status(&self) -> RunStatus {
        self.status
    }

    fn parent_run_id(&self) -> Option<Uuid> {
        self.parent_run_id
    }
    fn set_node_counts(&mut self, counts: BTreeMap<String, i64>) {
        self.node_counts_json = counts;
    }
    fn set_queue(&mut self, queue: RunQueueState) {
        self.queue = Some(queue);
    }
    fn set_waiting_for(&mut self, waits: Vec<NodeWait>) {
        self.waiting_for = waits;
    }

    fn set_worker_stop(&mut self, stop: Option<crate::run_core::runs::models::WorkerStop>) {
        self.worker_stop = stop;
    }

    fn set_not_waited_for(
        &mut self,
        facts: Vec<crate::run_core::group_outcomes::models::NotWaitedFor>,
    ) {
        self.not_waited_for = facts;
    }

    fn set_reason(&mut self, reason_code: Option<RunReasonCode>, help: Option<String>) {
        self.reason_code = reason_code;
        if let Some(failure) = self.failure.as_mut() {
            failure.help = help;
        }
    }
}

impl crate::run_core::runs::types::ListedNodeFields for RunNodeRecord {
    fn node_key(&self) -> &str {
        &self.node_key
    }
    fn status(&self) -> &str {
        &self.status
    }
    fn rows_affected(&self) -> Option<i64> {
        self.rows_affected
    }
    fn table_rows(&self) -> Option<i64> {
        self.table_rows
    }
    fn no_change_reason(&self) -> Option<&str> {
        self.no_change_reason.as_deref()
    }
    fn skipped_because_of(&self) -> Option<&str> {
        self.skipped_because_of.as_deref()
    }
    fn warning_count(&self) -> i64 {
        self.warning_count
    }
    fn started_at(&self) -> Option<DateTime<Utc>> {
        self.started_at
    }
    fn error_code(&self) -> Option<&str> {
        self.error_code.as_deref()
    }
    fn set_missing_secret(&mut self, message: Option<String>) {
        self.missing_secret = message;
    }
}

impl crate::run_core::runs::types::ListedRunNodesFields for RunNodesRecord {
    type Node = RunNodeRecord;
    fn run_id(&self) -> Uuid {
        self.run_id
    }
    fn nodes(&self) -> &[RunNodeRecord] {
        &self.nodes
    }
    fn nodes_mut(&mut self) -> &mut [RunNodeRecord] {
        &mut self.nodes
    }
    fn listed(run_id: Uuid, whole: bool, nodes: Vec<RunNodeRecord>) -> Self {
        Self {
            run_id,
            whole,
            nodes,
        }
    }
    fn into_nodes(self) -> Vec<RunNodeRecord> {
        self.nodes
    }
}

/// SQLBuild as the host of the run core: its runs' events go to Recall.
#[derive(Debug)]
pub(crate) struct SqlRunHost;

impl From<crate::store_recall::models::RecallAppendOutcome>
    for crate::run_core::runs::types::AppendedEvent
{
    fn from(outcome: crate::store_recall::models::RecallAppendOutcome) -> Self {
        Self {
            inserted: outcome.inserted,
            storage_id: outcome.storage_id,
            conflicting: outcome.conflict.is_some(),
        }
    }
}

impl crate::run_core::runs::types::RunHost for SqlRunHost {
    type Request = RunRequest;
    type Change = RunChange;
    type ChangeRequest = RunChangeRequest;
    type Claim = RunClaim;
    const UNREADABLE_SNAPSHOT: &'static str = crate::snapshots::constants::UNREADABLE_SNAPSHOT;
    const RUN_RECORD_UNREADABLE: &'static str = crate::snapshots::constants::RUN_RECORD_UNREADABLE;

    async fn release_mismatch(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Option<String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let Some(server) = crate::releases::main::release_version::release_version() else {
            return Ok((transaction, None));
        };
        let (transaction, rows) = dagnet_store::store::main::query::query(
            transaction,
            "SELECT sqb_version FROM {prefix}snapshots WHERE snapshot_id=$1",
            vec![dagnet_store::store::models::Parameter::Id(snapshot_id)],
        )
        .await?;
        let published_by: Option<&str> = rows
            .first()
            .and_then(|row| row.get("sqb_version"))
            .and_then(serde_json::Value::as_str);
        let reason = published_by
            .filter(|published_by| *published_by != server)
            .map(|published_by| {
                format!(
                    "this run's snapshot was published by SQLBuild {published_by} and the server runs SQLBuild {server}; publish it again from a location that runs SQLBuild {server}"
                )
            });
        Ok((transaction, reason))
    }
    type Record = RunRecord;
    const RUN_FIELDS: &'static str = "s.sqb_version, r.request_json AS rewrite_history, r.ignored_audit_failures, r.request_json AS narrowing, r.request_json AS backfill_window, r.request_json AS member_attempt, r.authored_json AS command, \
         r.request_json AS work, r.request_json AS stale_reads, r.request_json AS settings, r.request_json AS adhoc_jobs";
    type RunNodes = RunNodesRecord;

    fn invocation_tables() -> Vec<&'static str> {
        sqlbuild_recall::schema::constants::INVOCATION_TABLES
            .iter()
            .map(|table| sqlbuild_recall::schema::main::table_spec::table_spec(*table).name)
            .collect()
    }

    async fn describe_records(
        transaction: dagnet_store::store::models::ControlTransaction,
        runs: &mut [RunRecord],
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        let transaction =
            crate::runs::_helpers::groups::versions::version_policies(transaction, runs).await?;
        crate::runs::_helpers::lifecycle::failure_causes::failure_causes(transaction, runs).await
    }

    fn describe_events(
        runs: &mut [RunRecord],
        events: &[crate::run_core::runs::types::SchedulerEvent],
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        crate::runs::_helpers::groups::versions::skipped_versions(runs, events)
    }

    type NodeRecord = RunNodeRecord;
    type Definitions = crate::declarations::models::Definitions;
    type Job = crate::declarations::types::JobDefinition;
    type FitCache = Option<crate::runs::_helpers::groups::versions::Starter>;
    const VERSION_SKIPPED_EVENT: &'static str =
        sqlbuild_core::event_export::constants::VERSION_SKIPPED_EVENT_TYPE;
    const MEMBER_NEWER_VERSION_EVENT: &'static str =
        sqlbuild_core::event_export::constants::MEMBER_NEWER_VERSION_EVENT_TYPE;

    async fn refit_member(
        transaction: dagnet_store::store::models::ControlTransaction,
        runs: (&RunRequest, &RunRequest),
        version: (&dagnet_store::store::types::Row, &mut Self::FitCache),
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            crate::run_core::runs::models::VersionFit<RunRequest>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::groups::versions::version_fit(transaction, runs, version).await
    }

    async fn version_policy(
        transaction: dagnet_store::store::models::ControlTransaction,
        group: &RunRequest,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Option<VersionPolicy>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::groups::versions::group_policy(transaction, group).await
    }

    async fn node_inputs(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
        selection: &BTreeSet<String>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeSet<String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, nodes) =
            crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes(
                transaction,
                snapshot_id,
                selection,
            )
            .await?;
        let inputs: BTreeSet<String> = nodes
            .values()
            .filter_map(|node| node.definition.get("deps"))
            .filter_map(serde_json::Value::as_array)
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect();
        Ok((transaction, inputs))
    }

    fn version_skipped(
        request: &RunRequest,
        (job_group_run_id, started_generation): (Uuid, i64),
        skip: &crate::run_core::runs::models::SkippedVersion,
    ) -> (&'static str, serde_json::Value) {
        let platform = crate::platform::types::PlatformEvent::VersionSkipped {
            location_id: request.location_id,
            target: request.target.clone(),
            job_group_run_id,
            run_id: request.run_id,
            job_key: request.job_key.clone().unwrap_or_default(),
            skipped_generation: skip.generation,
            started_generation,
            reason_code: skip.reason_code.clone(),
            message: skip.message.clone(),
        };
        (
            platform.event_type(),
            serde_json::json!({"platform": platform}),
        )
    }

    fn launch_failed(
        request: &RunChangeRequest,
        claim_id: Uuid,
        code: &str,
    ) -> (&'static str, serde_json::Value) {
        let platform = crate::platform::types::PlatformEvent::LaunchFailed {
            run_id: request.run_id,
            claim_id,
            code: code.to_owned(),
        };
        (
            platform.event_type(),
            serde_json::json!({"platform": platform}),
        )
    }

    fn run_failed<'a>(
        transaction: dagnet_store::store::models::ControlTransaction,
        ended: (&'a RunChangeRequest, RunOutcome),
        origin: Option<&'a str>,
    ) -> crate::run_core::runs::types::HookFuture<'a, dagnet_store::store::models::ControlTransaction>
    {
        Box::pin(
            crate::runs::_helpers::lifecycle::run_failure::publish_run_failure(
                transaction,
                ended,
                origin,
            ),
        )
    }

    async fn authorize_run(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        (request, action): (&RunRequest, crate::run_core::runs::models::RunAction),
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_auth::credentials::models::AuditContext,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::permissions::authorize_execution(
            transaction,
            credentials,
            (
                request,
                crate::runs::_helpers::requests::permissions::run_action(action),
            ),
        )
        .await
    }

    async fn authorize_runs(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        (requests, action): (&[RunRequest], crate::run_core::runs::models::RunAction),
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::permissions::authorize_executions(
            transaction,
            credentials,
            (
                requests,
                crate::runs::_helpers::requests::permissions::run_action(action),
            ),
        )
        .await
    }

    async fn authorize_run_cancel(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        run_id: Uuid,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_auth::credentials::models::AuditContext,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::permissions::authorize_run_cancel(
            transaction,
            credentials,
            run_id,
        )
        .await
    }

    async fn authorize_action(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        action: crate::run_core::runs::models::RunAction,
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, _) =
            dagnet_auth::access::main::decisions::authorize_person::authorize_person(
                transaction,
                credentials,
                &crate::authorization::types::PermissionScope::action(
                    crate::runs::_helpers::requests::permissions::run_action(action),
                    None,
                ),
                dagnet_server::api::models::DefaultRole::None,
            )
            .await?;
        Ok(transaction)
    }

    fn next_attempt(
        latest: &RunRequest,
        (run_id, attempt): (Uuid, u8),
        (selection, write_set): crate::run_core::runs::types::NodeScope,
        requested_by: Option<&str>,
    ) -> RunRequest {
        RunRequest {
            run_id,
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(latest.run_id),
            chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
            requested_by: requested_by.map_or_else(|| latest.requested_by.clone(), str::to_owned),
            selection,
            write_set,
            retry: None,
            member_attempt: Some(attempt),
            ..latest.clone()
        }
    }

    async fn failure_policy(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
        job_key: &str,
        groups: bool,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            crate::run_core::runs::types::FailurePolicy,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, mut frozen) =
            crate::declarations::main::definitions::frozen_definitions::frozen_definitions(
                transaction,
                [snapshot_id],
            )
            .await?;
        let policy = frozen.take(snapshot_id).map(|definitions| {
            definitions
                .jobs
                .get(job_key)
                .or_else(|| {
                    groups
                        .then(|| definitions.groups.get(job_key).map(|group| &group.job))
                        .flatten()
                })
                .and_then(|job| job.on_failure)
        });
        Ok((transaction, policy))
    }

    async fn rerun_scope(
        transaction: dagnet_store::store::models::ControlTransaction,
        source: &RunRequest,
        nodes: &BTreeSet<String>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            (BTreeSet<String>, BTreeSet<String>),
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::rerun::rerun_scope(transaction, source, nodes).await
    }

    async fn frozen_rerun(
        transaction: dagnet_store::store::models::ControlTransaction,
        context: &dagnet_auth::credentials::models::AuditContext,
        rerun: &dagnet_server::runs::models::RerunRequest,
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, RunRequest),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, (_, request)) = crate::runs::_helpers::requests::rerun::frozen_rerun(
            transaction,
            (context, None),
            rerun,
        )
        .await?;
        Ok((transaction, request))
    }

    async fn frozen_retry(
        transaction: dagnet_store::store::models::ControlTransaction,
        ids: (Uuid, Uuid),
        retry: (&BTreeSet<String>, String),
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, RunRequest),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::rerun::frozen_retry(transaction, ids, retry).await
    }

    async fn queue_run(
        transaction: dagnet_store::store::models::ControlTransaction,
        request: &RunRequest,
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::main::requests::queue_run::queue_run(transaction, request).await
    }

    async fn retry_reads(
        store: &dagnet_store::store::models::ControlStore,
        source: &RunRequest,
        failed: &str,
    ) -> Result<(BTreeSet<String>, BTreeSet<String>), dagnet_store::store::errors::ControlError>
    {
        crate::runs::_helpers::lifecycle::retry_reads::retry_reads(store, source, failed).await
    }

    async fn blocked_nodes(
        store: &dagnet_store::store::models::ControlStore,
        snapshot_id: Uuid,
        nodes: (&BTreeSet<String>, &BTreeSet<String>),
    ) -> Result<BTreeSet<String>, dagnet_store::store::errors::ControlError> {
        let snapshot =
            crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(store, snapshot_id)
                .await?;
        Ok(crate::runs::_helpers::requests::past_runs::blocked_nodes(
            &snapshot, None, nodes,
        ))
    }

    fn widen_retry(
        queued: &mut RunRequest,
        source: &RunRequest,
        (built, writes): (&BTreeSet<String>, BTreeSet<String>),
    ) {
        queued.selection.extend(built.iter().cloned());
        queued.write_set.extend(writes);
        queued.jobs.clone_from(&source.jobs);
        crate::runs::_helpers::lifecycle::pinned_jobs::narrow_pinned_jobs(queued);
    }

    fn narrow_retry(
        retry: &mut RunRequest,
        (selection, write_set): (BTreeSet<String>, BTreeSet<String>),
    ) {
        retry.selection = selection;
        retry.write_set = write_set;
        crate::runs::_helpers::lifecycle::pinned_jobs::narrow_pinned_jobs(retry);
    }

    fn member_retry(
        source: &RunRequest,
        (retry_id, attempt): (Uuid, u8),
        (selection, write_set): (BTreeSet<String>, BTreeSet<String>),
        retry: RunRetry,
    ) -> RunRequest {
        RunRequest {
            run_id: retry_id,
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(source.run_id),
            chain_run_id: Some(source.chain_run_id.unwrap_or(source.run_id)),
            requested_by: dagnet_server::runs::constants::RETRY_ACTOR.into(),
            selection,
            write_set,
            retry: Some(retry),
            member_attempt: Some(attempt),
            stale_reads: Vec::new(),
            adhoc_group: None,
            ..source.clone()
        }
    }

    async fn decode_definitions(
        snapshot_id: Uuid,
        rows: Vec<dagnet_store::store::types::Row>,
    ) -> Result<Self::Definitions, dagnet_store::store::errors::ControlError> {
        let documents = tokio::task::spawn_blocking(move || {
            crate::snapshots::main::reads::decode_documents::decode_documents(rows)
        })
        .await??;
        crate::declarations::models::Definitions::frozen(snapshot_id, &documents)
    }

    fn log(line: &str) {
        crate::health::main::log_server_line::log_server_line(line);
    }

    const DEFINITION_DOCUMENTS: &'static [&'static str] =
        &crate::declarations::constants::DEFINITION_DOCUMENTS;

    fn group_declaration<'a>(
        request: &'a RunRequest,
        definitions: &'a Self::Definitions,
    ) -> Option<&'a crate::declarations::types::JobGroupDefinition> {
        request.group_declaration(definitions)
    }

    async fn definitions(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Self::Definitions,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, mut frozen) =
            crate::declarations::main::definitions::frozen_definitions::frozen_definitions(
                transaction,
                [snapshot_id],
            )
            .await?;
        Ok((transaction, frozen.take(snapshot_id)?))
    }

    fn planned_nodes(request: &RunRequest) -> crate::run_core::runs::models::PlannedNodes {
        use crate::run_core::runs::models::PlannedNodes;
        match request.command {
            RunCommand::Clone => PlannedNodes::Narrowed,
            RunCommand::Janitor => PlannedNodes::Replaced,
            _ => PlannedNodes::Fixed,
        }
    }

    const CHECK_KEY_PREFIX: &'static str = crate::runs::constants::AUDIT_KEY_PREFIX;

    fn rewrites_own_history(request: &RunRequest) -> bool {
        crate::runs::_helpers::requests::permissions::rewrites_history(
            request,
            std::slice::from_ref(request),
        )
    }

    async fn node_materializations(
        mut transaction: dagnet_store::store::models::ControlTransaction,
        listed: &BTreeMap<Uuid, BTreeSet<String>>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeMap<Uuid, BTreeMap<String, String>>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
        use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
        let mut materializations: BTreeMap<Uuid, BTreeMap<String, String>> = BTreeMap::new();
        for (snapshot_id, nodes) in listed {
            let decoded = match decoded_snapshot_nodes(*snapshot_id) {
                Some(shared) => shared,
                None => {
                    let read;
                    (transaction, read) =
                        read_snapshot_nodes(transaction, *snapshot_id, nodes).await?;
                    std::sync::Arc::new(read)
                }
            };
            let found = materializations.entry(*snapshot_id).or_default();
            for node in nodes {
                if let Some(materialization) = decoded
                    .get(node)
                    .and_then(|definition| definition.definition.get("materialization"))
                    .and_then(serde_json::Value::as_str)
                {
                    found.insert(node.clone(), materialization.to_owned());
                }
            }
        }
        Ok((transaction, materializations))
    }

    async fn database_files(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_ids: &BTreeSet<Uuid>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeMap<Uuid, String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files(
            transaction,
            snapshot_ids,
        )
        .await
    }

    async fn append_event(
        transaction: dagnet_store::store::models::ControlTransaction,
        event: dagnet_server::events::models::ControlEvent<'_>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            crate::run_core::runs::types::AppendedEvent,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, outcome) =
            crate::store_recall::main::append_control_event::append_control_event(
                transaction,
                event,
            )
            .await?;
        Ok((transaction, outcome.into()))
    }

    async fn append_events<'a>(
        transaction: dagnet_store::store::models::ControlTransaction,
        invocation: (
            &'a str,
            Vec<dagnet_server::events::models::ControlEvent<'a>>,
        ),
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, Vec<i64>),
        dagnet_store::store::errors::ControlError,
    > {
        crate::store_recall::main::append_control_events::append_control_events(
            transaction,
            invocation,
        )
        .await
    }

    async fn append_events_of_runs(
        transaction: dagnet_store::store::models::ControlTransaction,
        events: Vec<dagnet_server::events::models::ControlEvent<'_>>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Vec<crate::run_core::runs::types::AppendedEvent>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, outcomes) =
            crate::store_recall::main::append_control_events_of_runs::append_control_events_of_runs(
                transaction,
                events,
            )
            .await?;
        Ok((transaction, outcomes.into_iter().map(Into::into).collect()))
    }
}

impl crate::run_core::runs::types::RunRequestFields for RunRequest {
    fn pools(&self) -> &BTreeMap<String, PoolSlots> {
        &self.pools
    }
    fn pools_mut(&mut self) -> &mut BTreeMap<String, PoolSlots> {
        &mut self.pools
    }
    fn run_id(&self) -> Uuid {
        self.run_id
    }
    fn snapshot_id(&self) -> Uuid {
        self.snapshot_id
    }
    fn selection(&self) -> &BTreeSet<String> {
        &self.selection
    }
    fn write_set(&self) -> &BTreeSet<String> {
        &self.write_set
    }
    fn target(&self) -> &str {
        &self.target
    }
    fn location_id(&self) -> Uuid {
        self.location_id
    }
    fn job_key(&self) -> Option<&str> {
        self.job_key.as_deref()
    }
    fn parent_run_id(&self) -> Option<Uuid> {
        self.parent_run_id
    }
    fn member_attempt(&self) -> Option<u8> {
        self.member_attempt
    }
    fn retry(&self) -> Option<RunRetry> {
        self.retry
    }
    fn set_retry(&mut self, retry: Option<RunRetry>) {
        self.retry = retry;
    }
    fn set_snapshot_id(&mut self, snapshot_id: Uuid) {
        self.snapshot_id = snapshot_id;
    }
    fn set_selection(&mut self, selection: BTreeSet<String>) {
        self.selection = selection;
    }
    fn set_scope(&mut self, (selection, write_set): crate::run_core::runs::types::NodeScope) {
        self.selection = selection;
        self.write_set = write_set;
    }
    fn requested_by(&self) -> &str {
        &self.requested_by
    }
    fn set_requested_by(&mut self, requested_by: String) {
        self.requested_by = requested_by;
    }
    fn kind(&self) -> RunKind {
        self.kind
    }
    fn priority(&self) -> i64 {
        self.priority
    }
    fn chain_run_id(&self) -> Option<Uuid> {
        self.chain_run_id
    }
    fn rerun_of_run_id(&self) -> Option<Uuid> {
        self.rerun_of_run_id
    }
    fn origin(&self) -> RunOrigin {
        self.origin
    }
    fn stale_reads(&self) -> &[crate::run_core::runs::models::StaleRead] {
        &self.stale_reads
    }
    fn set_stale_reads(&mut self, reads: Vec<crate::run_core::runs::models::StaleRead>) {
        self.stale_reads = reads;
    }
    fn queued_run(
        &self,
        pending: usize,
        stored: serde_json::Value,
    ) -> dagnet_server::runs::models::QueuedRun<'_> {
        use dagnet_server::runs::types::AdmissionRequest;
        dagnet_server::runs::models::QueuedRun {
            admission: self.admission(),
            image_id: self.image_id.as_deref(),
            kind: self.kind.as_str(),
            origin: self.origin.as_str(),
            job_key: self.job_key.as_deref(),
            root_run_id: self.root_run_id,
            trigger_id: self.trigger_id,
            tick_id: self.tick_id,
            rerun_of_run_id: self.rerun_of_run_id,
            requested_by: &self.requested_by,
            selection: &self.selection,
            pending,
            stored,
        }
    }
}
