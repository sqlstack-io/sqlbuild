//! Post an outbox's queue in order, a batch at a time, retrying through an outage.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use dagnet_api::api::errors::ClientError;

use crate::worker::constants::{OUTBOX_BATCH_CHANGES, OUTBOX_BATCH_WINDOW};
use crate::worker::main::retry_through_outage::retry_through_outage;
use crate::worker::models::{Grace, OutboxShared, Unsent};
use crate::worker::types::OutboxChange;

/// Post the queue in order, a batch at a time through `post`, until the outbox closes with nothing left or sending fails.
pub fn send_changes<C: OutboxChange>(
    shared: &OutboxShared<C>,
    mut post: impl FnMut(&[C]) -> Result<(), ClientError>,
    (grace, lost): (Grace, &AtomicBool),
) {
    loop {
        let batch: Vec<C> = {
            let mut state = shared.locked();
            loop {
                if state.failure.is_some() || (state.closing && state.queued.is_empty()) {
                    return;
                }
                let waited: Option<Duration> = state.oldest.map(|oldest| oldest.elapsed());
                let due: bool = state.flushing
                    || state.confirming > 0
                    || state.closing
                    || state.queued.len() >= OUTBOX_BATCH_CHANGES
                    || waited.is_some_and(|waited| waited >= OUTBOX_BATCH_WINDOW);
                if due && !state.queued.is_empty() {
                    break;
                }
                let timeout = waited.map(|waited| OUTBOX_BATCH_WINDOW.saturating_sub(waited));
                state = shared.wait(state, timeout);
            }
            let count: usize = state.queued.len().min(OUTBOX_BATCH_CHANGES);
            state.queued.iter().take(count).cloned().collect()
        };
        let sent = retry_through_outage((grace, lost), || {
            let answer = post(&batch);
            if answer.as_ref().is_err_and(ClientError::retryable) {
                shared.locked().waiting_out = true;
                shared.wake.notify_all();
            }
            answer
        });
        let mut state = shared.locked();
        state.waiting_out = false;
        match sent {
            Ok(_) => {
                state.queued.drain(..batch.len());
                state.acknowledged += batch.len() as u64;
                if state.queued.is_empty() {
                    state.oldest = None;
                }
            }
            Err(unsent) => {
                state.answering = matches!(
                    &unsent,
                    Unsent::Refused(
                        ClientError::Rejected(status) | ClientError::Refused { status, .. }
                    ) if !matches!(status.as_u16(), 401 | 403 | 410)
                );
                state.failure = Some(undelivered(&unsent));
            }
        }
        drop(state);
        shared.wake.notify_all();
    }
}

/// Why the run's changes stopped, naming an older server's upgrade order or the outage.
fn undelivered(unsent: &Unsent) -> String {
    match unsent {
        Unsent::Refused(ClientError::Rejected(status))
            if matches!(status.as_u16(), 401 | 403 | 410) =>
        {
            "the control server has already ended this run or given it to another worker, so the worker's queued changes were not applied".into()
        }
        Unsent::Refused(ClientError::Rejected(status))
            if matches!(status.as_u16(), 404 | 405 | 422) =>
        {
            "the control server is older than this worker and refused its run events; upgrade the server before its workers".into()
        }
        Unsent::Refused(
            refused @ ClientError::Refused {
                status: reqwest::StatusCode::UNPROCESSABLE_ENTITY,
                ..
            },
        ) => format!(
            "the control server is older than this worker and refused its run events; upgrade the server before its workers: {refused}"
        ),
        unsent => format!("the worker stopped reporting its run: {unsent}"),
    }
}
