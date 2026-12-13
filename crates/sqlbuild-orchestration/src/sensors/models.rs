//! Published conditions and immutable attempts share one sensor abstraction.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::declarations::models::{DeclaredAt, TriggerStatus};
use crate::group_outcomes::models::JobGroupRootFailure;
use crate::platform::models::PlatformEventKind;
use crate::runs::models::{NodeOutcome, RunNarrowing, RunOutcome};

/// What wakes a sensor; a sensor without one polls every `minimum_interval_seconds`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorCondition {
    PlatformEvent {
        kinds: BTreeSet<PlatformEventKind>,
    },
    RunEvent {
        job_key: String,
        kinds: BTreeSet<RunEventKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        executed_successfully: Option<BTreeSet<String>>,
        /// Which runs of a job group wake the sensor, by what part of the group they ran; unset, a full run and a rerun of what a run didn't finish. A job's sensor takes none, so a partial run of the job never wakes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scopes: Option<BTreeSet<RunScope>>,
    },
    NodeEvent {
        selection: BTreeSet<String>,
        kinds: BTreeSet<NodeEventKind>,
    },
    /// Checks, audits and SQL tests that run inside runs, by node key.
    CheckEvent {
        selection: BTreeSet<String>,
        kinds: BTreeSet<CheckEventKind>,
    },
    SourceNewData {
        selection: BTreeSet<String>,
    },
    SourceStale {
        selection: BTreeSet<String>,
        #[schema(value_type = u32, minimum = 1)]
        after_seconds: NonZeroU32,
    },
}

/// How a check, audit or SQL test that ran inside a run fell short.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CheckEventKind {
    Failed,
    Warn,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum NodeEventKind {
    Success,
    Failed,
    Recovered,
}

impl NodeEventKind {
    /// The past-tense word for the transition, as an event summary says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Success => "succeeded",
            Self::Failed => "failed",
            Self::Recovered => "recovered",
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RunEventKind {
    Completed,
    Success,
    Warn,
    Failed,
    Cancelled,
    /// A group member the group did not run because a job it depends on failed.
    Skipped,
    /// A group member that failed nothing of its own and skipped nodes because another member's nodes did not succeed.
    Blocked,
}

impl RunEventKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Success => "success",
            Self::Warn => "warn",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
            Self::Blocked => "blocked",
        }
    }

    #[must_use]
    pub const fn matches(self, outcome: RunOutcome) -> bool {
        matches!(
            (self, outcome),
            (Self::Completed, _)
                | (Self::Success, RunOutcome::Success)
                | (Self::Warn, RunOutcome::Warn)
                | (Self::Failed, RunOutcome::Failed)
                | (Self::Cancelled, RunOutcome::Cancelled)
                | (Self::Skipped, RunOutcome::Skipped)
                | (Self::Blocked, RunOutcome::Blocked)
        )
    }
}

/// What part of its job or group a run ran: all of it, what an earlier run of it left unfinished, or a filter a person picked.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RunScope {
    #[default]
    Full,
    RerunOfFailures,
    Filtered,
}

impl RunScope {
    /// What part of its job or group a run narrowed by `narrowing` and rerunning `rerun_of` ran. Any narrowing at launch is a filter a person picked, except the one a run page's "Rerun what didn't succeed + downstream" writes: `failed:<run>+,run:<run>`.
    #[must_use]
    pub(crate) fn of(narrowing: Option<&RunNarrowing>, rerun_of: Option<Uuid>) -> Self {
        let reruns_failures = |narrowing: &RunNarrowing| {
            let ([only], true) = (narrowing.select.as_slice(), narrowing.exclude.is_empty()) else {
                return false;
            };
            only.split_once(',').is_some_and(|(failed, run)| {
                failed
                    .strip_prefix("failed:")
                    .and_then(|failed| failed.strip_suffix('+'))
                    .is_some_and(|id| run.strip_prefix("run:") == Some(id))
            })
        };
        match (narrowing, rerun_of) {
            (None, Some(_)) => Self::RerunOfFailures,
            (None, None) => Self::Full,
            (Some(narrowing), Some(_)) if reruns_failures(narrowing) => Self::RerunOfFailures,
            (Some(_), _) => Self::Filtered,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::RerunOfFailures => "rerun_of_failures",
            Self::Filtered => "filtered",
        }
    }
}

/// What a `run_event` condition watches, as its scans read it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunWatch<'a> {
    pub(crate) job_key: &'a str,
    pub(crate) kinds: &'a BTreeSet<RunEventKind>,
    pub(crate) executed_successfully: Option<&'a BTreeSet<String>>,
    pub(crate) scopes: Option<&'a BTreeSet<RunScope>>,
}

/// The part of a stored run request that says what part of its job or group it ran.
#[derive(Debug, Deserialize)]
pub(crate) struct ScopedRequest {
    #[serde(default)]
    pub(crate) narrowing: Option<RunNarrowing>,
    #[serde(default)]
    pub(crate) rerun_of_run_id: Option<Uuid>,
}

impl ScopedRequest {
    /// What part of its job or group the stored run request `request_json` ran.
    pub(crate) fn scope_of(
        request_json: &serde_json::Value,
    ) -> Result<RunScope, serde_json::Error> {
        let request: Self = serde_json::from_value(request_json.clone())?;
        Ok(RunScope::of(
            request.narrowing.as_ref(),
            request.rerun_of_run_id,
        ))
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct TerminalSensorRun {
    pub(crate) run_id: Uuid,
    pub(crate) status: RunOutcome,
    pub(crate) last_event_storage_id: i64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct NodeSensorEvent {
    pub(crate) run_id: Uuid,
    pub(crate) node_key: String,
    pub(crate) status: NodeOutcome,
    pub(crate) finished_storage_id: i64,
    pub(crate) job_key: Option<String>,
    pub(crate) occurred_at: DateTime<Utc>,
}

/// A sensor: the function the location runs, and the condition that wakes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SensorDefinition {
    pub description: String,
    /// `None` polls every `minimum_interval_seconds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<SensorCondition>,
    /// The decorated function's name, such as `orders_failed`.
    pub function: String,
    pub code_hash: String,
    #[schema(value_type = u32, minimum = 1)]
    pub minimum_interval_seconds: NonZeroU32,
    /// How long one call of the function may take before its tick fails.
    #[schema(value_type = u32, minimum = 1)]
    pub timeout_seconds: NonZeroU32,
    #[serde(default)]
    pub default_status: TriggerStatus,
    /// What a paused sensor does with the events that arrived while it was paused when it's turned on; `None` asks the operator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_resume: Option<SensorResume>,
    /// The targets the declaration is limited to; empty for every target.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub targets: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_at: Option<DeclaredAt>,
}

/// What a sensor turned back on does with the events from while it was paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SensorResume {
    /// Deliver every event from the paused period, in order.
    CatchUp,
    /// Start from now; events from the paused period are never delivered.
    Skip,
}

/// The events a paused sensor hasn't handled: what it catches up on, or skips, when it's turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PausedBacklog {
    /// Counted up to 1,000.
    pub events: usize,
    /// Whether counting stopped before the newest event, at 1,000 events or a bounded scan, so there may be more; `events` can then be 0.
    pub more: bool,
}

/// A paused sensor that a change would turn on with missed events and neither a `resume` nor an `on_resume` to say what to do with them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SensorChoiceNeeded {
    pub trigger_id: Uuid,
    pub name: String,
    /// Counted up to 1,000.
    pub events: usize,
    /// Whether counting stopped early, so there may be more; `events` can then be 0.
    pub more: bool,
}

/// A paused sensor, as a person deciding how to turn it back on sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PausedSensor {
    pub backlog: PausedBacklog,
    /// When an operator paused it; `None` when its code pauses it.
    pub paused_at: Option<DateTime<Utc>>,
    pub on_resume: Option<SensorResume>,
    /// Whether the reader may choose to skip: they hold trigger.toggle and sensor.reset_cursor on every node of the target.
    pub can_skip: bool,
}

/// One event a sensor's function is called with; `id` is stable across redeliveries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorEvent {
    Run {
        id: String,
        occurred_at: DateTime<Utc>,
        job: String,
        run_id: Uuid,
        status: RunOutcome,
        error: Option<String>,
        failed_nodes: Vec<String>,
        failed_checks: Vec<String>,
        target: String,
        url: Option<String>,
        /// A group run's first 20 root failures, or for a blocked member the ones that held it back; empty otherwise.
        #[serde(default)]
        root_failures: Vec<JobGroupRootFailure>,
        #[serde(default)]
        failed_node_count: i64,
        #[serde(default)]
        skipped_node_count: i64,
        /// Skipped nodes whose cause another member job built.
        #[serde(default)]
        upstream_skipped_node_count: i64,
        #[serde(default)]
        scope: RunScope,
    },
    Node {
        id: String,
        occurred_at: DateTime<Utc>,
        run_id: Uuid,
        job: Option<String>,
        node: String,
        event: NodeEventKind,
        target: String,
        url: Option<String>,
    },
    Check {
        id: String,
        occurred_at: DateTime<Utc>,
        run_id: Uuid,
        job: Option<String>,
        check: String,
        status: CheckEventKind,
        target: String,
        url: Option<String>,
    },
    SourceNewData {
        id: String,
        occurred_at: DateTime<Utc>,
        source: String,
        data_version: Option<String>,
        target: String,
    },
    SourceStale {
        id: String,
        occurred_at: DateTime<Utc>,
        source: String,
        data_version: Option<String>,
        after_seconds: u32,
        target: String,
    },
    Platform {
        id: String,
        event: PlatformEventKind,
        occurred_at: DateTime<Utc>,
        #[schema(value_type = Object)]
        details: serde_json::Value,
    },
}

impl SensorEvent {
    #[must_use]
    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.identity().1
    }

    #[must_use]
    pub fn id(&self) -> &str {
        self.identity().0
    }

    /// The fields every event has: its ID and when it happened.
    const fn identity(&self) -> (&str, DateTime<Utc>) {
        match self {
            Self::Run {
                id, occurred_at, ..
            }
            | Self::Node {
                id, occurred_at, ..
            }
            | Self::Check {
                id, occurred_at, ..
            }
            | Self::SourceNewData {
                id, occurred_at, ..
            }
            | Self::SourceStale {
                id, occurred_at, ..
            }
            | Self::Platform {
                id, occurred_at, ..
            } => (id.as_str(), *occurred_at),
        }
    }

    /// One line naming the event, such as `run 0190… of orders_job failed`.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Run {
                job,
                run_id,
                status,
                ..
            } => format!("run {run_id} of {job} ended {}", status.as_str()),
            Self::Node {
                node,
                run_id,
                event,
                ..
            } => format!("{node} {} in run {run_id}", event.word()),
            Self::Check {
                check,
                run_id,
                status,
                ..
            } => format!(
                "{check} {} in run {run_id}",
                match status {
                    CheckEventKind::Failed => "failed",
                    CheckEventKind::Warn => "warned",
                }
            ),
            Self::SourceNewData { source, .. } => format!("{source} has new data"),
            Self::SourceStale {
                source,
                after_seconds,
                ..
            } => format!("{source} is older than {after_seconds} seconds"),
            Self::Platform { event, .. } => format!("platform event {}", event.as_str()),
        }
    }
}

/// A run a sensor's function asked for; the key defaults to the event ID and the job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestedRun {
    pub job: String,
    pub run_key: String,
}

/// Storage order is authoritative even when a fact's occurrence time predates earlier pages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorCursor {
    pub event_storage_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
}

/// What one call of a sensor's function returned; only the fenced scheduler applies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorFunctionOutcome {
    /// The function returned `None`.
    Handled {
        cursor: Option<String>,
    },
    Skipped {
        cursor: Option<String>,
        reason: String,
    },
    Requested {
        cursor: Option<String>,
        runs: Vec<RequestedRun>,
    },
    /// The function raised: its traceback.
    Failed {
        error: String,
    },
    TimedOut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorEvaluationRequest {
    pub evaluation_id: Uuid,
    pub trigger_id: Uuid,
    /// The sensor's name, which the location finds its declaration by.
    pub sensor: String,
    pub location_id: Uuid,
    pub target: String,
    pub snapshot_id: Uuid,
    pub definition: SensorDefinition,
    pub definition_fingerprint: String,
    pub cursor: SensorCursor,
    /// The event the function is called with; `None` for a polling sensor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<SensorEvent>,
    /// The cursor once the event is handled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_after: Option<SensorCursor>,
    pub epoch: i64,
    pub requested_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorEvaluationOutcome {
    Requested,
    /// The function returned: runs it started, requests the job's `skip` overlap dropped, or why it skipped.
    Completed {
        cursor: SensorCursor,
        run_ids: Vec<Uuid>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        skipped: Vec<SkippedRequest>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skip_reason: Option<String>,
        /// The operator who skipped the event instead of the function handling it; `skip_reason` is theirs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skipped_by: Option<String>,
    },
    /// The function raised, or asked for something the server refused; `error` explains it.
    Failed {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    TimedOut,
    /// The tick ended unfinished; only `Unanswered` counts toward a failing sensor.
    Abandoned {
        reason: AbandonReason,
    },
}

/// Why a tick ended before its function's answer was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AbandonReason {
    /// The location didn't answer before the tick's work expired.
    Unanswered,
    /// The location replaced the work, as when it restarted.
    Superseded,
    /// The location published again while the tick ran.
    Republished,
    /// The sensor was paused while the tick ran.
    Paused,
    /// The sensor's cursor was reset or moved while the tick ran.
    CursorReset,
    /// Another scheduler took over while the tick ran.
    LeaderChanged,
    /// An operator skipped the tick's event while the tick was still out.
    Skipped,
}

/// A run key the sensor matched but did not queue: the job's overlap is `skip` and `active_run_id` was active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkippedRequest {
    pub run_key: String,
    pub active_run_id: Uuid,
}

/// The runs one evaluation queued and the requests it skipped, in request order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SensorRequests {
    pub run_ids: Vec<Uuid>,
    pub skipped: Vec<SkippedRequest>,
}

impl SensorEvaluationRequest {
    /// The value the function sees as `ctx.cursor`: a polling sensor's own value; an event sensor's position belongs to the server.
    pub fn function_cursor(&self) -> Option<&str> {
        self.cursor
            .custom
            .as_deref()
            .filter(|_| self.event.is_none())
    }
}

impl SensorEvaluationOutcome {
    pub(crate) const COMPLETED: &'static str = "completed";
    pub(crate) const ABANDONED: &'static str = "abandoned";

    #[must_use]
    pub const fn phase(&self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Completed { .. } => "completed",
            Self::Failed { .. } => "failed",
            Self::TimedOut => "timed_out",
            Self::Abandoned { .. } => "abandoned",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorEvaluationFact {
    pub request: SensorEvaluationRequest,
    pub outcome: SensorEvaluationOutcome,
}

/// What the newest tick leaves for the next: resume it, wait until a time, or go ahead; `Recheck` goes ahead because the newest tick no longer decodes.
#[derive(Debug)]
pub(crate) enum PreviousTick {
    Resume(Box<SensorEvaluationRequest>),
    Wait(DateTime<Utc>),
    Proceed,
    Recheck,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DueSensor {
    pub(crate) trigger_id: Uuid,
    pub(crate) name: String,
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
    pub(crate) snapshot_id: Uuid,
    pub(crate) definition_json: SensorDefinition,
    pub(crate) status: TriggerStatus,
}

/// A sensor's committed position and recent checks, for a person who may list the target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSensorState {
    /// Absent until the sensor first commits a cursor.
    pub cursor: Option<PersonSensorCursor>,
    /// Fingerprint of the published definition; a check with another one ran older code.
    pub definition_fingerprint: String,
    /// Newest first.
    pub evaluations: Vec<PersonSensorEvaluation>,
    /// Runs the sensor requested, by run key, newest first.
    pub run_requests: Vec<PersonSensorRunRequest>,
    /// Present while the latest ticks fail.
    pub failing: Option<SensorFailing>,
    /// Present while the sensor is paused: what turning it on would catch up on or skip.
    pub paused: Option<PausedSensor>,
}

/// The event position a condition reads from, and a polling sensor's own value after secret redaction; the value needs view.evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSensorCursor {
    pub event_storage_id: i64,
    pub custom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSensorEvaluation {
    pub evaluation_id: Uuid,
    /// The latest phase: `requested` alone means the tick is in flight; otherwise `completed`, `failed`, `timed_out` or `abandoned`.
    pub phase: String,
    /// What the function did: `handled`, `skipped`, `started`, `failed`, `timed_out`, `abandoned`, or `running` while in flight.
    pub outcome: String,
    pub requested_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub cursor_before: PersonSensorCursor,
    /// Present when the tick completed.
    pub cursor_after: Option<PersonSensorCursor>,
    /// The event the function was called with; absent for a polling sensor.
    pub event_id: Option<String>,
    pub event_summary: Option<String>,
    /// The runs the tick started.
    pub run_ids: Vec<Uuid>,
    /// Why the function skipped, redacted; needs view.evidence.
    pub skip_reason: Option<String>,
    /// The failure code of a failed tick.
    pub failure_code: Option<String>,
    /// The traceback or refusal of a failed tick, redacted; needs view.evidence.
    pub error: Option<String>,
    /// For each requested run the job's `skip` overlap dropped, the run that was active.
    pub skipped_for: Vec<Uuid>,
    /// Why an abandoned tick ended before its answer was committed.
    pub abandoned_because: Option<AbandonReason>,
    /// The operator who skipped the tick's event, so the function wasn't called.
    pub skipped_by: Option<String>,
    /// Why the tick's details are missing: an earlier release recorded them in a form this one can't read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<String>,
    pub definition_fingerprint: String,
}

/// A sensor whose latest ticks failed: since when, and the event it is stuck on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SensorFailing {
    /// Why the newest failing tick failed, when the function gave no error, as for a location that didn't answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When the first of the failed ticks since the last good one started.
    pub since: DateTime<Utc>,
    pub failed_ticks: usize,
    /// The event the failed ticks were called with; absent for a polling sensor.
    pub event_id: Option<String>,
    pub event_summary: Option<String>,
}

/// A run key is redacted and withheld like the custom cursor it usually derives from: empty without view.evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSensorRunRequest {
    pub run_key: String,
    pub run_id: Uuid,
    pub evaluation_id: Uuid,
    pub queued_at: DateTime<Utc>,
    pub status: crate::runs::models::RunStatus,
}

/// One call `sqb sensor try` asks a location interpreter for: local code, no published hash, nothing recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorTrial {
    pub sensor: String,
    pub target: String,
    /// `None` calls a polling sensor once.
    pub event: Option<SensorEvent>,
}

/// Which event `sqb sensor try` calls a sensor with, or `Recent` to list the ones it could.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "choice", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorEventChoice {
    Recent { limit: u32 },
    Latest,
    Event { event_id: String },
    Run { run_id: Uuid },
}

/// A published sensor and the events a trial chose for it, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SensorTrialEvents {
    pub sensor: String,
    pub function: String,
    /// `None` for a polling sensor, which is called with no event.
    pub when: Option<SensorCondition>,
    pub timeout_seconds: u32,
    pub events: Vec<SensorEvent>,
}

/// A published sensor and its committed cursor.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredSensor {
    pub(crate) definition_json: SensorDefinition,
    pub(crate) cursor_json: Option<SensorCursor>,
    pub(crate) status: Option<TriggerStatus>,
    pub(crate) snapshot_id: Uuid,
}

/// One recorded phase of a sensor check; its columns always read, its fact may be in an earlier release's form.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredEvaluationEvent {
    pub(crate) evaluation_id: Uuid,
    pub(crate) phase: String,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) subject_event_id: Option<String>,
    pub(crate) fact_json: serde_json::Value,
}

/// One recorded phase of a current sensor's newest tick, with the sensor it belongs to.
#[derive(Debug, Deserialize)]
pub(crate) struct NewestTickEvent {
    pub(crate) trigger_id: Uuid,
    #[serde(flatten)]
    pub(crate) event: StoredEvaluationEvent,
}

/// A run one of those newest ticks requested.
#[derive(Debug, Deserialize)]
pub(crate) struct NewestRunRequest {
    pub(crate) run_id: Uuid,
    pub(crate) evaluation_id: Uuid,
}

/// A run key the sensor requested and the run it made.
#[derive(Debug, Deserialize)]
pub(crate) struct StoredRunRequest {
    pub(crate) run_key: String,
    pub(crate) run_id: Uuid,
    pub(crate) evaluation_id: Uuid,
    pub(crate) queued_at: DateTime<Utc>,
    pub(crate) status: crate::runs::models::RunStatus,
}

/// Where a sensor reads events: its trigger, location, target and snapshot, and the UI origin run links start with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EventScope<'a> {
    pub(crate) trigger_id: Uuid,
    pub(crate) location_id: Uuid,
    pub(crate) target: &'a str,
    pub(crate) snapshot_id: Uuid,
    pub(crate) origin: Option<&'a str>,
}

/// Which way a condition reads its events: forward after a cursor position, or back from before one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    After(i64),
    Before(i64),
}

/// The matching events one page held, at most the limit asked for, in reading order.
#[derive(Debug, Default)]
pub(crate) struct Scanned {
    pub(crate) events: Vec<SensorEvent>,
    /// The position of the last row read: the last match when the limit stopped the read.
    pub(crate) last: Option<i64>,
    /// Whether the page was full, so more may follow.
    pub(crate) full: bool,
    /// Rows of a kind the sensor watches that can't be read, passed over in reading order.
    pub(crate) unreadable: Vec<crate::platform::models::UnreadableRow>,
}

/// The oldest event a sensor has not handled, or how far its cursor may move without one.
#[derive(Debug)]
pub(crate) enum NextEvent {
    Found {
        event: Box<SensorEvent>,
        cursor_after: SensorCursor,
    },
    /// No matching event: the cursor past what was read, and whether more remains to read now.
    Nothing { cursor: SensorCursor, more: bool },
}
