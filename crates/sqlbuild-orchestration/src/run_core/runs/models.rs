//! Run vocabulary a host-independent run core shares with its host.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use dagnet_server::groups::models::QueueWait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::run_core::runs::types::RunRequestFields as _;

/// An input a group member read that an earlier member of its group run built on an older version, and whose content has changed since.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StaleRead {
    pub node_key: String,
    /// The version the member that built it ran.
    pub built_on_generation: i64,
    /// The first published version after that one in which the node's content differs; never later than the reading member's own version.
    pub changed_in_generation: i64,
    pub built_by_run_id: Uuid,
}

/// A published version a member of a group run passed over as it started, because that version can't serve it; the member ran the newest version that could.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SkippedVersion {
    pub generation: i64,
    /// Why: `group_removed`, `member_removed`, `group_changed`, `selection_removed`, `access_denied`, `database_file_changed` or `unreadable`; runs recorded before access was checked again also show `writes_more` and `rewrites_history`.
    pub reason_code: String,
    /// The reason as one plain sentence, such as `removes support_job from the group`.
    pub message: String,
    /// The member job that passed over the version.
    #[serde(default)]
    pub job_key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Job,
    /// Stored runs and events written before the rename say `group`, which still reads.
    #[serde(rename = "job_group", alias = "group")]
    JobGroup,
    Adhoc,
}

impl RunKind {
    /// The value the control store's `kind` column holds; a job group's is `group`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Job => "job",
            Self::JobGroup => "group",
            Self::Adhoc => "adhoc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunOrigin {
    Manual,
    Schedule,
    Sensor,
    Rerun,
    Backfill,
}

impl RunOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Schedule => "schedule",
            Self::Sensor => "sensor",
            Self::Rerun => "rerun",
            Self::Backfill => "backfill",
        }
    }
}

/// Which retry of the job's `[retry]` policy a run is, and when it may start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRetry {
    pub attempt: u8,
    pub not_before: DateTime<Utc>,
}

/// A queued run's place in claim order within its location and target, and what holds it back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunQueueState {
    /// 1-based, in the order the scheduler claims: priority, then queue time.
    pub position: u32,
    /// Empty when nothing holds the run back and it starts on a free worker.
    pub waits: Vec<QueueWait>,
}

/// The level of a line a node logged with `ctx.log`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeLogLevel {
    Info,
    Warning,
    Error,
}

impl NodeLogLevel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeOutcome {
    Success,
    Warn,
    Failed,
    Skipped,
    Cancelled,
    /// The run stopped before it reached the node: nothing upstream failed or skipped it.
    NotRun,
}

impl NodeOutcome {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Warn => "warn",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Cancelled => "cancelled",
            Self::NotRun => "not_run",
        }
    }
}

/// One lineage edge between two nodes of a run: `from` is a node that `to` reads, in the snapshot the run was pinned to.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
pub struct RunEdgeRecord {
    pub from: String,
    pub to: String,
}

/// Why a run ended without succeeding, from a closed set; a failed run always has one, except from a worker of a release before codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunReasonCode {
    /// A node the run built failed.
    NodeFailed,
    /// The command failed outside any node, such as while loading, compiling or planning.
    CommandFailed,
    /// The worker refused the run before building anything, such as for a write outside its frozen set, a missing secret or a project that differs from its snapshot.
    RunRefused,
    /// The worker couldn't start the run, such as when it couldn't read its execution.
    WorkerStartFailed,
    /// The worker lost its control server or its claim while running.
    ControlLost,
    /// The server refused the worker's reports, so the run's record stops at the refusal.
    ReportsRefused,
    /// The worker stopped or vanished without reporting an outcome.
    WorkerLost,
    /// The supervisor deliberately stopped the worker without a result.
    SupervisorStopped,
    /// The launcher refused the run's worker configuration, such as an image it can't run.
    LaunchRejected,
    /// The launcher couldn't start the worker.
    LaunchFailed,
    /// The launcher's container API didn't answer on any launch attempt, so the worker never started.
    LauncherUnavailable,
    /// The snapshot the run pinned can't be read.
    SnapshotUnreadable,
    /// The run's own stored record can't be read.
    RunRecordUnreadable,
    /// A member of the group run failed.
    MemberFailed,
    /// A member didn't run because a member it depends on didn't succeed.
    UpstreamNotSucceeded,
    /// A person, service account or the server cancelled the run.
    Cancelled,
    /// The run's snapshot came from a different SQLBuild release than the server's, so no worker of the server's release may run it.
    ReleaseMismatch,
    /// A code from a newer release than this one.
    #[serde(other)]
    Other,
}

/// A node a claimed run waits for, and the run holding it when that run shares its location and target.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct WaitingNode {
    pub(crate) run_id: Uuid,
    pub(crate) node_key: String,
    pub(crate) holder: Option<Uuid>,
    pub(crate) holder_job: Option<String>,
}

/// A running run's hold on a concurrency slot; the run is named only when it belongs to the listed target.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct QueueHolder {
    pub(crate) held: String,
    pub(crate) run_id: Option<Uuid>,
}

/// A run of a job that holds the job while it runs.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RunningJob {
    pub(crate) run_id: Uuid,
    pub(crate) job_key: String,
}

/// Fairness covers runnable launcher scopes, not queues the installation cannot dispatch.
#[derive(Clone, Copy, Debug)]
pub struct RunDispatch<'a> {
    pub scope: Option<(Uuid, &'a str)>,
    pub eligible: Option<&'a BTreeSet<(Uuid, String)>>,
}

impl<'a> From<Option<(Uuid, &'a str)>> for RunDispatch<'a> {
    fn from(scope: Option<(Uuid, &'a str)>) -> Self {
        Self {
            scope,
            eligible: None,
        }
    }
}

impl<'a> From<(Uuid, &'a str)> for RunDispatch<'a> {
    fn from(scope: (Uuid, &'a str)) -> Self {
        Some(scope).into()
    }
}

/// How the server stopped a run's worker: when it asked it to stop, the grace it gave, when it killed it, and the exit code it ended the run with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WorkerStop {
    /// The newest SIGTERM; null when the server only killed the worker.
    pub sigterm_at: Option<DateTime<Utc>>,
    /// How long the server waits after SIGTERM before SIGKILL, at least; a Python step stopping can extend it up to the server's `max_cancel_grace`.
    pub grace_seconds: u32,
    pub sigkill_at: Option<DateTime<Utc>>,
    /// The worker's exit code when the server ended the run after it exited; null when the worker reported the end itself.
    pub exit_code: Option<i64>,
}

/// One node's finishing fact as the run core reads it.
#[derive(Clone, Copy, Debug)]
pub struct FinishedNodeView<'a> {
    pub node_key: &'a str,
    pub outcome: NodeOutcome,
    pub rows_affected: Option<i64>,
    pub table_rows: Option<i64>,
    pub no_change_reason: Option<&'a str>,
    pub error_code: Option<&'a str>,
    pub skipped_because_of: Option<&'a str>,
    /// What the host did to the node, as the run's node row records it.
    pub action: Option<&'static str>,
    pub warning_count: usize,
    pub soft_skip: bool,
}

/// A run change as the run core reads it: the host's change by reference, with the reports only the host reads folded into `Report`.
#[derive(Clone, Copy, Debug)]
pub enum ChangeView<'a> {
    Launched {
        container_id: Option<&'a str>,
    },
    LaunchFailed {
        code: &'a str,
    },
    LaunchRetrying,
    LaunchInterrupted,
    Started,
    NodeStarted {
        node_key: &'a str,
    },
    NodeProgress {
        node_key: &'a str,
        rows_so_far: i64,
    },
    NodeLog {
        node_key: &'a str,
        level: NodeLogLevel,
        message: &'a str,
    },
    NodeStopping {
        node_key: &'a str,
        grace_seconds: u32,
    },
    NodeFinished(FinishedNodeView<'a>),
    NodesHeldBack,
    CheckStarted {
        node_key: &'a str,
    },
    CheckFinished {
        node_key: &'a str,
        outcome: NodeOutcome,
    },
    Compiled,
    Planned {
        node_keys: &'a BTreeSet<String>,
    },
    Unresponsive,
    Recovered,
    CancelRequested {
        actor: &'a str,
        reason: &'a str,
    },
    ForceCancelRequested {
        actor: &'a str,
        reason: &'a str,
    },
    WorkerLost {
        worker_id: uuid::Uuid,
    },
    WorkerSignalled {
        signal: dagnet_server::worker::models::WorkerSignal,
        at: chrono::DateTime<chrono::Utc>,
        grace_seconds: u32,
    },
    Finished {
        outcome: dagnet_server::runs::models::RunOutcome,
        reason: &'a str,
        reason_code: Option<RunReasonCode>,
        exit_code: Option<i64>,
        /// What the worker suggests doing about the failure, when it sent any.
        help: Option<&'a str>,
    },
    ClaimsReleased {
        node_keys: &'a BTreeSet<String>,
    },
    AuditFailuresIgnored {
        count: u32,
    },
    StatementsConfirmedStopped {
        node_keys: &'a BTreeSet<String>,
    },
    LostRunBlockCleared,
    /// The warehouse user the run's worker connected as.
    WarehouseUser {
        user: &'a str,
    },
    /// How many statements the run sent without its run tag.
    UntaggedStatements {
        count: u32,
    },
    /// When the warehouse itself stops every statement the run sends.
    WarehouseDeadline {
        at: chrono::DateTime<chrono::Utc>,
    },
    /// A report only the host reads, such as its warehouse user or deliveries; the run core records it and projects nothing.
    Report,
}

/// How the plan a run reports before any of its nodes starts may change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannedNodes {
    /// The run reports no plan.
    Fixed,
    /// The plan only removes nodes.
    Narrowed,
    /// The plan replaces the nodes and may add ones the run lacks.
    Replaced,
}

/// A run the scheduler ended because its worker stopped or was stopped without reporting, so its warehouse statements may still be writing `node_keys`, the latest run to start each of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Takeover {
    pub run_id: Uuid,
    pub node_keys: BTreeSet<String>,
    /// The warehouse user its worker connected as, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse_user: Option<String>,
    /// How many statements it sent without its run tag, which no warehouse search can find.
    #[serde(default)]
    pub untagged_statements: u32,
    /// When the nodes stop being blocked if its statements can't be confirmed stopped: its warehouse deadline plus a margin where the warehouse enforced one, else `stale_claim_timeout` after the scheduler ended it.
    pub clears_at: DateTime<Utc>,
}

/// Virtual parents and physical children use the same lifecycle evidence during group progress.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct JobGroupRun<R> {
    pub(crate) request_json: R,
    pub(crate) queued_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub(crate) ignored_audit_failures: i64,
    #[serde(flatten)]
    pub(crate) state: dagnet_server::runs::models::ChangingRun,
}

/// A group member whose stored request no longer decodes, as its own columns say: it counts with the group's other members by its job and status, and runs, retries and admits nothing.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct UnreadableMember {
    pub(crate) run_id: uuid::Uuid,
    pub(crate) job_key: String,
    #[serde(default)]
    pub(crate) ignored_audit_failures: i64,
    #[serde(flatten)]
    pub(crate) state: dagnet_server::runs::models::ChangingRun,
}

#[derive(Debug)]
pub(crate) struct JobGroupContext<H: crate::run_core::runs::types::RunHost> {
    pub(crate) parent: JobGroupRun<H::Request>,
    /// The members whose stored request decodes.
    pub(crate) children: Vec<JobGroupRun<H::Request>>,
    /// The members whose stored request doesn't.
    pub(crate) unreadable: Vec<UnreadableMember>,
    pub(crate) definitions: H::Definitions,
    /// When a schedule or sensor had the group run start, which members' `start_by` counts from; `None` when a person started it or no member has one.
    pub(crate) started_for: Option<chrono::DateTime<chrono::Utc>>,
    /// The member attempts in the group run that a person started, which ignore `start_by`: a person's retry, and any automatic retry of one; read only when `started_for` is set.
    pub(crate) started_by_person: BTreeSet<uuid::Uuid>,
}

impl<H: crate::run_core::runs::types::RunHost> JobGroupContext<H> {
    /// The group the run runs, declared or ad hoc.
    pub(crate) fn declaration(
        &self,
    ) -> Option<&dagnet_server::groups::models::JobGroupDefinition<H::Job>> {
        H::group_declaration(&self.parent.request_json, &self.definitions)
    }

    /// Every member, readable or not, for the rules that read only its job and status: what a member waits for, what held it back, and how the group ends.
    pub(crate) fn members(
        &self,
    ) -> impl Iterator<Item = dagnet_server::groups::models::JobGroupMember<'_>> + Clone {
        let readable = self.children.iter().filter_map(|child| {
            Some(dagnet_server::groups::models::JobGroupMember {
                run_id: child.request_json.run_id(),
                job_key: child.request_json.job_key()?,
                status: child.state.status,
                attempt: child.request_json.member_attempt(),
            })
        });
        let unreadable =
            self.unreadable
                .iter()
                .map(|member| dagnet_server::groups::models::JobGroupMember {
                    run_id: member.run_id,
                    job_key: &member.job_key,
                    status: member.state.status,
                    attempt: None,
                });
        readable.chain(unreadable)
    }

    /// Why a person can't retry or cancel `job` in this group run: it isn't a member, or its stored record can't be read.
    pub(crate) fn no_member(&self, job: &str) -> dagnet_store::store::errors::ControlError {
        let message = if self.unreadable.iter().any(|member| member.job_key == job) {
            format!(
                "{job}'s stored run record can't be read, so this job group run can't retry or cancel it; start a new run instead"
            )
        } else {
            format!("{job} is not a member of this job group run")
        };
        dagnet_store::store::errors::ControlError::Invalid(message)
    }
}

/// A node's end the run core decided on.
#[derive(Clone, Debug)]
pub struct NodeEnd {
    pub node_key: String,
    pub outcome: NodeOutcome,
    pub rows_affected: Option<i64>,
    pub table_rows: Option<i64>,
    pub no_change_reason: Option<String>,
    pub error_code: Option<String>,
    pub skipped_because_of: Option<String>,
    pub error_message: Option<String>,
    pub phase: Option<String>,
}

/// Whether a published version can serve a group member as it starts.
pub enum VersionFit<R> {
    /// The version is the one the member already runs.
    Own,
    /// The member frozen again from the version.
    Serves(Box<R>),
    /// It can't, with a reason code and the reason as one plain sentence.
    Skipped(&'static str, String),
}

/// Whether a failed run's retry was queued, and whether it stays inside a group run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuedRetry {
    None,
    Run,
    Member,
}

/// A person's retry of a member job inside its group run, which is still going: the member's next attempt there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RetryMemberRequest {
    /// A new random (UUID v4) or time-ordered (UUID v7) ID; name-based (v5) IDs are refused as the server derives those.
    pub run_id: Uuid,
    pub job_group_run_id: Uuid,
    pub job_key: String,
    pub scope: RetryMemberScope,
    pub reason: String,
}

/// What a person's member retry builds again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RetryMemberScope {
    /// The member's failed, cancelled and unreached nodes, with those it skipped because of them.
    UnfinishedNodes,
    /// Every node the member selects in the group run.
    WholeJob,
}

/// Browser cancellation cannot supply an actor, claim or lifecycle transition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelRunRequest {
    pub run_id: Uuid,
    pub event_id: Uuid,
    pub reason: String,
    /// Kill the run's worker now instead of waiting for it to stop; only while the run is already being cancelled.
    #[serde(default)]
    pub force: bool,
}

/// A person's cancel of a member job inside its group run, while the member is still queued or running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelMemberRequest {
    pub event_id: Uuid,
    pub job_group_run_id: Uuid,
    pub job_key: String,
    pub reason: String,
    /// Kill the member's worker now instead of waiting for it to stop; only while the member is already being cancelled.
    #[serde(default)]
    pub force: bool,
}

/// What a person asks to do to a run, which the host authorizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunAction {
    /// Run its nodes again.
    Rerun,
    /// Stop it.
    Cancel,
}

/// A finished run's worker invocation the server still holds, for its location to copy into the target's own Recall store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryInvocation {
    pub invocation_id: String,
    /// RFC 3339, as the invocation's rows carry it.
    pub invocation_started_at: String,
    pub run_id: uuid::Uuid,
    pub run_ended_at: chrono::DateTime<chrono::Utc>,
}

/// The last finished run one page of a Recall delivery listing named, and when the listing's first page was read, which fixes its windows; the next page starts after that run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryRunCursor {
    pub ended_at: chrono::DateTime<chrono::Utc>,
    pub run_id: uuid::Uuid,
    pub listed_at: chrono::DateTime<chrono::Utc>,
}

/// The finished runs of a target one Recall delivery listing reads: those that ended at or after `since` and, with the server's `run_log_days`, only within the rolling windows; after `after` when continuing, at most `limit` runs.
#[derive(Clone, Copy, Debug)]
pub struct RecallDeliveryWindow {
    pub since: chrono::DateTime<chrono::Utc>,
    pub after: Option<RecallDeliveryRunCursor>,
    pub limit: Option<usize>,
    pub run_log_days: Option<u16>,
}

/// One page of the worker invocations and scheduler decisions of a target's finished runs, oldest run first, and the run the next page starts after; `next` is absent on the last page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecallDeliveryRunsPage {
    pub invocations: Vec<RecallDeliveryInvocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<RecallDeliveryRunCursor>,
    /// The server's `run_log_days` the windows came from, which the location's delivery report carries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_log_days: Option<u16>,
}

/// What a worker's heartbeat learns: whether to stop, and which nodes other runs still hold.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HeartbeatResponse {
    pub cancel_requested: bool,
    /// The run writes each of these once a later heartbeat no longer lists it.
    #[serde(default)]
    pub waiting_nodes: BTreeSet<String>,
    /// Ended runs whose statements may still write nodes another run handed this one, which it hasn't started; it stops each before writing them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takeovers: Vec<Takeover>,
}

/// What storing one run event did, as the run core settles it.
#[derive(Clone, Copy, Debug)]
pub struct AppendedEvent {
    /// The store held the event and this one is new.
    pub inserted: bool,
    pub storage_id: Option<i64>,
    /// The store already held a different fact under the event's ID.
    pub conflicting: bool,
}
