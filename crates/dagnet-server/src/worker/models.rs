use chrono::{DateTime, Utc};
use dagnet_api::api::models::ControlClient;
use serde::Deserialize;
use uuid::Uuid;
#[derive(Clone, Debug)]
pub struct WorkerConnection {
    pub(crate) connection: ControlClient,
    pub(crate) run_url: reqwest::Url,
    pub(crate) run_id: Uuid,
    pub(crate) claim_id: Uuid,
}
/// A physical launcher uses the database clock and current liveness, never an old run event.
#[derive(Debug, Deserialize)]
pub struct RunObservation {
    pub status: crate::groups::models::RunStatus,
    pub cancel_requested_at: Option<DateTime<Utc>>,
    /// Whether a person forced the cancel, so the worker is killed without its grace period; read from the force's event.
    #[serde(default)]
    pub force_cancel_requested: bool,
    pub claimed_at: Option<DateTime<Utc>>,
    /// When the run's newest launch was interrupted before its container started, while the run waits to start; its next launch follows it.
    #[serde(default)]
    pub launch_interrupted_at: Option<DateTime<Utc>>,
    pub last_heartbeat_at: Option<DateTime<Utc>>,
    pub observed_at: DateTime<Utc>,
    /// When the last Python step its worker reported stopping reaches the end of its cancel grace; read from the steps' stopping events.
    #[serde(default)]
    pub stopping_until: Option<DateTime<Utc>>,
}
