use dagnet_server::scheduler::models::SensorEventChoice;
use std::path::PathBuf;
/// Where the events come from: a server through the saved session, or a local `dev` store.
#[derive(Clone, Debug)]
pub enum EventSource {
    Server {
        origin: String,
        ca: Option<PathBuf>,
        location_id: uuid::Uuid,
    },
    Development {
        store_url: String,
    },
}

/// One trial: the sensor, the project and target its code runs for, and how the event is chosen.
#[derive(Clone, Debug)]
pub struct SensorTrialArguments {
    pub sensor: String,
    pub project_dir: PathBuf,
    pub target: String,
    pub choice: SensorEventChoice,
    pub source: EventSource,
}

/// The host supplies its event payload alongside the fields used for display.
#[derive(Debug)]
pub struct TrialEvent<E> {
    pub id: String,
    pub occurred_at: chrono::DateTime<chrono::Utc>,
    pub summary: String,
    pub payload: E,
}

#[derive(Debug)]
pub struct TrialEvents<E> {
    pub sensor: String,
    pub function: String,
    pub polling: bool,
    pub run_events: bool,
    pub timeout_seconds: u32,
    pub events: Vec<TrialEvent<E>>,
}

/// The host selects a target and reads the project's own event types.
#[derive(Debug)]
pub struct SensorHost<E> {
    pub program: &'static str,
    pub store: &'static str,
    pub effective_target: fn(&std::path::Path, Option<String>) -> Result<Option<String>, String>,
    pub trial_events: crate::sensor::types::ReadEvents<E>,
}
