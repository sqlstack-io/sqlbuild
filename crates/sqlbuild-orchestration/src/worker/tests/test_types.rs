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

/// How long ago a supervisor sent SIGTERM and how much grace the worker's stopping steps have left, under a 10-minute cap.
pub(super) struct KillDueTestCase {
    pub(super) description: &'static str,
    pub(super) elapsed_seconds: u64,
    pub(super) stopping_left_seconds: u64,
    pub(super) expected_kill: bool,
}

/// A `[server] max_cancel_grace` value and the cap it sets in seconds, or its refusal.
pub(super) struct MaxCancelGraceTestCase {
    pub(super) description: &'static str,
    pub(super) text: &'static str,
    pub(super) expected_cap: Result<u64, &'static str>,
}

/// How long a worker went unheard before it lost its server, and the grace its Python steps get.
pub(super) struct LostControlGraceTestCase {
    pub(super) description: &'static str,
    pub(super) silent_seconds: u64,
    pub(super) expected_grace_seconds: u64,
    /// Whether the steps stop, with the worker's stop margin, before the server's silence limit releases the run's claims.
    pub(super) expected_before_release: bool,
}
