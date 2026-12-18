//! Start sending a run's lifecycle changes in ordered batches, on a thread with its own HTTP client.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::worker::constants::CONTROL_GRACE_VARIABLE;
use crate::worker::errors::WorkerError;
use crate::worker::models::WorkerClient;
use crate::worker::types::RunOutbox;
use dagnet_worker::worker::main::send_changes::send_changes;
use dagnet_worker::worker::models::{Grace, Outbox, OutboxShared};

/// Changes pushed from now on are sent under `client`'s claim; while the server is unreachable they wait, in order, for at most `grace` or until `lost` is set.
pub fn open_outbox(
    client: &WorkerClient,
    (grace, lost): (Duration, Arc<AtomicBool>),
) -> Result<RunOutbox, WorkerError> {
    let shared: Arc<OutboxShared<_>> = Arc::default();
    let sending = Arc::clone(&shared);
    let grace = Grace {
        period: grace,
        variable: CONTROL_GRACE_VARIABLE,
    };
    let sender = client.sender_thread("sqlbuild-run-events", move |client, runtime| {
        send_changes(
            &sending,
            |batch| runtime.block_on(client.report_batch(batch)).map(drop),
            (grace, &lost),
        );
    })?;
    Ok(Outbox {
        shared,
        sender: Some(sender),
    })
}
