//! How a worker retries through an outage and batches its changes.

use std::time::Duration;

/// The first wait before retrying a request the server didn't answer; each later wait doubles.
pub const OUTAGE_FIRST_WAIT: Duration = Duration::from_millis(200);
/// The longest wait between retries during an outage.
pub const OUTAGE_LONGEST_WAIT: Duration = Duration::from_secs(5);
/// The most changes a worker sends in one request.
pub(crate) const OUTBOX_BATCH_CHANGES: usize = 200;
/// How long the first queued change waits for others to share its request.
pub(crate) const OUTBOX_BATCH_WINDOW: Duration = Duration::from_millis(250);
/// The most changes queued before a reporting thread waits for the sender.
pub(crate) const OUTBOX_QUEUED_CHANGES: usize = 10_000;
/// How much of a conflicting change's content the outbox quotes in its anomaly.
pub(crate) const CHANGE_OPENING_CHARS: usize = 400;
