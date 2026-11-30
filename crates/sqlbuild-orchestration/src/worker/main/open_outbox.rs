//! Start sending a run's lifecycle changes in ordered batches, on a thread with its own HTTP client.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::worker::_helpers::outbox::send_changes;
use crate::worker::errors::WorkerError;
use crate::worker::models::{OutboxShared, RunOutbox, WorkerClient};

/// Changes pushed from now on are sent under `client`'s claim; while the server is unreachable they wait, in order, for at most `grace` or until `lost` is set.
pub fn open_outbox(
    client: &WorkerClient,
    (grace, lost): (Duration, Arc<AtomicBool>),
) -> Result<RunOutbox, WorkerError> {
    let shared: Arc<OutboxShared> = Arc::default();
    let sending: Arc<OutboxShared> = Arc::clone(&shared);
    let sender = client.sender_thread("sqlbuild-run-events", move |client, runtime| {
        send_changes(&sending, (client, runtime), (grace, &lost));
    })?;
    Ok(RunOutbox {
        shared,
        sender: Some(sender),
    })
}
