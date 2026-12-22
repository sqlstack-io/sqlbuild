//! A second change queued after a first one, and what the queue holds afterwards.

use crate::runs::models::RunChange;

pub(super) struct OutboxAdmissionTestCase {
    pub(super) description: &'static str,
    /// Whether the second change reuses the first one's event ID.
    pub(super) same_event_id: bool,
    pub(super) second: RunChange,
    /// Whether queueing the second change fails as a conflict.
    pub(super) expected_conflict: bool,
    pub(super) expected_queued: Vec<RunChange>,
}
