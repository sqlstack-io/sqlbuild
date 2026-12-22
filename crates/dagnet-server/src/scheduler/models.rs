use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use dagnet_api::api::errors::ApiError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
/// What a sensor turned back on does with the events from while it was paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SensorResume {
    /// Deliver every event from the paused period, in order.
    CatchUp,
    /// Start from now; events from the paused period are never delivered.
    Skip,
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

/// Operator changes are immutable facts; clearing an override restores the published code default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TriggerChange {
    /// Turn the trigger on; for a sensor with events from while it was paused, `resume` says what to do with them, overriding its `on_resume`.
    Enable {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume: Option<SensorResume>,
    },
    Pause,
    /// Restore the published code default; when that turns a paused sensor on, `resume` applies as for `Enable`.
    ResetDefault {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume: Option<SensorResume>,
    },
    SetCursor {
        time: DateTime<Utc>,
    },
    /// A sensor reads every retained event again from the start.
    ResetCursor,
    /// A sensor's stuck `event` counts as delivered without calling the function again.
    SkipEvent {
        event: String,
    },
}

/// Several trigger changes made together, all or nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerChangeBatch {
    /// Only `enable`, `pause` and `reset_default`, each on its own trigger.
    pub changes: Vec<TriggerChangeRequest>,
}

/// What a batch of trigger changes did: each change applied or already made, in order, or nothing because some sensors need a choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerBatchOutcome {
    Applied(Vec<bool>),
    ChoiceNeeded(Vec<SensorChoiceNeeded>),
}

impl TriggerChange {
    /// What a change that turns a paused sensor on does with its missed events, when the operator chose.
    #[must_use]
    pub const fn resume(&self) -> Option<SensorResume> {
        match self {
            Self::Enable { resume } | Self::ResetDefault { resume } => *resume,
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerChangeRequest {
    pub event_id: uuid::Uuid,
    pub trigger_id: uuid::Uuid,
    pub actor: String,
    pub reason: String,
    pub change: TriggerChange,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerChangeRecord {
    pub request_json: TriggerChangeRequest,
    pub occurred_at: DateTime<Utc>,
    pub snapshot_id: uuid::Uuid,
}
/// One operator change of a trigger, as a person reads it: what changed, who changed it, when and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonTriggerChange {
    /// The change's own ID, as recorded in the security audit.
    pub event_id: uuid::Uuid,
    pub change: TriggerChange,
    /// The audited actor, such as `principal:<id>` for a person.
    pub actor: String,
    /// The person's name when the actor is a person who still exists.
    pub actor_name: Option<String>,
    /// The operator's reason, with credential-shaped text redacted.
    pub reason: String,
    pub occurred_at: DateTime<Utc>,
    /// The publication that was current when the change was made.
    pub snapshot_id: uuid::Uuid,
}

/// Which event a trial calls a sensor with, or `Recent` to list the ones it could.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "choice", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorEventChoice {
    Recent { limit: u32 },
    Latest,
    Event { event_id: String },
    Run { run_id: Uuid },
}

/// How a trial chooses events: at most one of `latest`, `event` and `run`, else the newest `limit`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
pub struct SensorEventsQuery {
    limit: Option<u32>,
    latest: Option<bool>,
    event: Option<String>,
    run: Option<Uuid>,
}

impl TryFrom<SensorEventsQuery> for SensorEventChoice {
    type Error = ApiError;
    fn try_from(options: SensorEventsQuery) -> Result<Self, Self::Error> {
        Ok(
            match (options.latest.unwrap_or(false), options.event, options.run) {
                (false, None, None) => SensorEventChoice::Recent {
                    limit: options.limit.unwrap_or(10),
                },
                (true, None, None) => SensorEventChoice::Latest,
                (false, Some(event_id), None) => SensorEventChoice::Event { event_id },
                (false, None, Some(run_id)) => SensorEventChoice::Run { run_id },
                _ => {
                    return Err(ApiError {
                        status: StatusCode::BAD_REQUEST,
                        message: "choose at most one of latest, event and run".into(),
                        decision_id: None,
                        code: None,
                        field: None,
                        cause: None,
                    });
                }
            },
        )
    }
}

impl SensorEventChoice {
    #[must_use]
    pub fn query(&self) -> [(&'static str, String); 1] {
        match self {
            SensorEventChoice::Recent { limit } => [("limit", limit.to_string())],
            SensorEventChoice::Latest => [("latest", "true".to_owned())],
            SensorEventChoice::Event { event_id } => [("event", event_id.clone())],
            SensorEventChoice::Run { run_id } => [("run", run_id.to_string())],
        }
    }
}

/// A live trigger and the snapshot it was published in.
#[derive(Debug, Deserialize)]
pub struct PublishedTrigger {
    pub trigger_id: Uuid,
    pub name: String,
    pub location_id: Uuid,
    pub location_name: String,
    pub target: String,
    pub snapshot_id: Uuid,
}

use dagnet_control::scheduler::models::SchedulerLease;
/// Process identity survives cycles; the database remains authoritative for leadership.
#[derive(Clone, Debug)]
pub struct SchedulerState {
    pub(crate) holder: Uuid,
    pub(crate) lease: Option<SchedulerLease>,
    pub(crate) pruned_at: Option<std::time::Instant>,
    /// The address people reach the UI at, which sensor events link runs under.
    pub(crate) origin: Option<String>,
    /// The server's health, which each cycle reports to.
    pub(crate) health: Option<crate::health::models::ServerHealth>,
}

impl SchedulerState {
    #[must_use]
    pub const fn lease(&self) -> Option<&SchedulerLease> {
        self.lease.as_ref()
    }

    #[must_use]
    pub const fn new(holder: Uuid) -> Self {
        Self {
            holder,
            lease: None,
            pruned_at: None,
            origin: None,
            health: None,
        }
    }

    /// The state whose cycles report to the server's `health`.
    #[must_use]
    pub fn with_health(self, health: crate::health::models::ServerHealth) -> Self {
        Self {
            health: Some(health),
            ..self
        }
    }

    /// The state whose sensor events link runs under `origin`, such as `https://example.com`.
    #[must_use]
    pub fn with_origin(self, origin: Option<String>) -> Self {
        Self { origin, ..self }
    }
}

#[derive(Clone, Debug)]
pub struct SchedulerCycle {
    pub leader: bool,
    pub evaluated: usize,
    pub ticks: usize,
    pub unresponsive: usize,
    pub wait_for: std::time::Duration,
    /// When `wait_for` was read, so the loop wakes on time however long the store takes afterwards.
    pub wait_from: std::time::Instant,
    pub timings: CycleTimings,
}

/// Wall time per cycle phase, which separates a late wake from slow store writes.
#[derive(Clone, Debug)]
pub struct CycleTimings {
    pub started_at: DateTime<Utc>,
    pub lease: std::time::Duration,
    pub triggers: std::time::Duration,
    pub monitor: std::time::Duration,
    pub prune: std::time::Duration,
    pub next_due: std::time::Duration,
}

impl CycleTimings {
    pub fn total(&self) -> std::time::Duration {
        self.lease + self.triggers + self.monitor + self.prune + self.next_due
    }
}

/// Which due triggers a scheduler drain evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueKind {
    Schedule,
    Sensor,
}

impl DueKind {
    /// The `triggers.kind` it reads.
    pub fn stored(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Sensor => "sensor",
        }
    }
}

/// Failures the scheduler has retried in a row: worker launcher requests, fences of one step, and cycles stopped at the control database's statement limit since the last that completed, with since when and how long such a streak may last before health says the scheduler is failing.
#[derive(Clone, Debug)]
pub struct SchedulerRetries {
    pub launcher_failures: u32,
    /// The step the latest cycles were fenced in, when a lease check named it.
    pub fenced_step: Option<dagnet_store::store::models::LeaseStep>,
    /// How many cycles in a row ended fenced in `fenced_step`.
    pub fences: u32,
    /// The last cycle ended fenced, so the next one, which finds the lease gone, still belongs to the same run of fences.
    pub rejoining: bool,
    pub timeouts: u32,
    pub timed_out_since: Option<tokio::time::Instant>,
    pub failing_after: std::time::Duration,
}

impl Default for SchedulerRetries {
    fn default() -> Self {
        Self {
            launcher_failures: 0,
            fenced_step: None,
            fences: 0,
            rejoining: false,
            timeouts: 0,
            timed_out_since: None,
            failing_after: crate::scheduler::constants::TIMED_OUT_FAILING_AFTER,
        }
    }
}

/// The watchdog can renew the dedicated lease, never open a writer transaction.
#[derive(Clone, Debug)]
pub(crate) struct LeaseRenewal(dagnet_store::store::models::ControlStore);
impl From<&dagnet_store::store::models::ControlStore> for LeaseRenewal {
    fn from(store: &dagnet_store::store::models::ControlStore) -> Self {
        Self(store.clone())
    }
}
impl LeaseRenewal {
    pub(crate) async fn renew(
        &self,
        lease: &SchedulerLease,
    ) -> Result<SchedulerLease, dagnet_store::store::errors::ControlError> {
        dagnet_control::scheduler::main::renew_lease::renew_lease(&self.0, lease).await
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TriggerStatus {
    #[default]
    Running,
    Paused,
}

impl TriggerStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct DueTrigger<Definition, Job, Kind> {
    pub trigger_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub job_key: String,
    pub snapshot_id: Uuid,
    pub image_id: Option<String>,
    pub definition_json: Definition,
    pub job_json: Job,
    pub run_kind: Kind,
    pub started_at: DateTime<Utc>,
    pub last_tick_for: Option<DateTime<Utc>>,
    pub status: TriggerStatus,
}
