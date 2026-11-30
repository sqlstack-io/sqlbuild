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
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let independent = {
        let _entered = runtime.enter();
        WorkerClient {
            connection: client.connection.independent()?,
            ..client.clone()
        }
    };
    let shared: Arc<OutboxShared> = Arc::default();
    let sending: Arc<OutboxShared> = Arc::clone(&shared);
    let sender = std::thread::Builder::new()
        .name("sqlbuild-run-events".into())
        .spawn(move || send_changes(&sending, (&independent, &runtime), (grace, &lost)))?;
    Ok(RunOutbox {
        shared,
        sender: Some(sender),
    })
}
