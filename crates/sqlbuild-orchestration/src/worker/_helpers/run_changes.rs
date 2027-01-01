//! A run's lifecycle change as the worker's outbox queues it.

use uuid::Uuid;

use crate::runs::models::RunChangeRequest;
use dagnet_run_process::run_process::types::OutboxChange;

impl OutboxChange for RunChangeRequest {
    fn event_id(&self) -> Uuid {
        self.event_id
    }

    /// The change itself, without the run and claim every change of the run shares.
    fn content(&self) -> String {
        serde_json::to_string(&self.change).unwrap_or_default()
    }
}
