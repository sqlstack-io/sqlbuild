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
