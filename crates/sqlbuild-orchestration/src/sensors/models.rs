//! Published conditions and immutable attempts share one sensor abstraction.

use dagnet_server::scheduler::models::SensorResume;
use std::collections::BTreeSet;
use std::num::NonZeroU32;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::runs::models::RunNarrowing;
use dagnet_server::declarations::models::DeclaredAt;
use dagnet_server::events::models::PlatformEventKind;
use dagnet_server::group_outcomes::models::JobGroupRootFailure;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::scheduler::models::TriggerStatus;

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

/// One call `sqb sensor try` asks a location interpreter for: local code, no published hash, nothing recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorTrial {
    pub sensor: String,
    pub target: String,
    /// `None` calls a polling sensor once.
    pub event: Option<SensorEvent>,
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
