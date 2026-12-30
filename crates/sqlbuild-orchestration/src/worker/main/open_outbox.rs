//! Start sending a run's lifecycle changes in ordered batches, on a thread with its own HTTP client.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::runs::models::RunChangeRequest;
use crate::worker::constants::CONTROL_GRACE_VARIABLE;
use crate::worker::errors::WorkerError;
use crate::worker::models::WorkerClient;
use crate::worker::types::RunOutbox;
use dagnet_run_process::run_process::main::send_changes::send_changes;
use dagnet_run_process::run_process::models::{Grace, Outbox, OutboxShared};

/// Changes pushed from now on are sent under `client`'s claim; while the server is unreachable they wait, in order, for at most `grace` or until `lost` is set.
pub fn open_outbox(
    client: &WorkerClient,
    (grace, lost): (Duration, Arc<AtomicBool>),
) -> Result<RunOutbox, WorkerError> {
    let grace = Grace {
        period: grace,
        variable: CONTROL_GRACE_VARIABLE,
    };
    Outbox::open(|sending: Arc<OutboxShared<RunChangeRequest>>| {
        client
            .0
            .sender_thread("sqlbuild-run-events", move |client, runtime| {
                let client = WorkerClient(client);
                send_changes(
                    &sending,
                    |batch| runtime.block_on(client.report_batch(batch)).map(drop),
                    (grace, &lost),
                );
            })
    })
}
