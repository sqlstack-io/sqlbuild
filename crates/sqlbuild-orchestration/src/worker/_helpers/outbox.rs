//! A run's ordered change queue: build threads add to it, one sender thread posts it in batches.

use std::sync::atomic::AtomicBool;
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::api::errors::ClientError;
use crate::runs::models::RunChangeRequest;
use crate::worker::constants::{OUTBOX_BATCH_CHANGES, OUTBOX_BATCH_WINDOW, OUTBOX_QUEUED_CHANGES};
use crate::worker::errors::WorkerError;
use crate::worker::main::retry_through_outage::retry_through_outage;
use crate::worker::models::{OutboxShared, OutboxState, RunOutbox, Unsent, WorkerClient};

impl OutboxShared {
    pub(crate) fn locked(&self) -> MutexGuard<'_, OutboxState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, OutboxState>,
        timeout: Option<Duration>,
    ) -> MutexGuard<'a, OutboxState> {
        match timeout {
            Some(timeout) => {
                self.wake
                    .wait_timeout(state, timeout)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => self
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner),
        }
    }
}

impl RunOutbox {
    /// Queue `request` after every earlier change. Waits only while the queue is full; fails once sending has stopped, with why.
    pub fn push(&self, request: RunChangeRequest) -> Result<(), WorkerError> {
        let mut state = self.shared.locked();
        while state.failure.is_none() && state.queued.len() >= OUTBOX_QUEUED_CHANGES {
            state = self.shared.wait(state, None);
        }
        if let Some(failure) = &state.failure {
            return Err(WorkerError::Unreported(failure.clone()));
        }
        state.oldest.get_or_insert_with(Instant::now);
        state.queued.push_back(request);
        drop(state);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Wait until the server has acknowledged every queued change; fails if sending stopped first.
    pub fn drain(&self) -> Result<(), WorkerError> {
        let mut state = self.shared.locked();
        state.flushing = true;
        self.shared.wake.notify_all();
        while state.failure.is_none() && !state.queued.is_empty() {
            state = self.shared.wait(state, None);
        }
        state.flushing = false;
        match &state.failure {
            Some(failure) => Err(WorkerError::Unreported(failure.clone())),
            None => Ok(()),
        }
    }

    /// Why sending stopped, when the server refused a batch but still answers this run's single reports.
    pub fn refusal(&self) -> Option<String> {
        let state = self.shared.locked();
        state.failure.clone().filter(|_| state.answering)
    }

    /// Send what is queued, within the grace period, then stop the sender.
    pub fn close(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        self.shared.locked().closing = true;
        self.shared.wake.notify_all();
        if let Some(sender) = self.sender.take() {
            drop(sender.join());
        }
    }
}

impl Drop for RunOutbox {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Post the queue in order, a batch at a time, until the outbox closes with nothing left or sending fails.
pub(crate) fn send_changes(
    shared: &OutboxShared,
    (client, runtime): (&WorkerClient, &tokio::runtime::Runtime),
    (grace, lost): (Duration, &AtomicBool),
) {
    loop {
        let batch: Vec<RunChangeRequest> = {
            let mut state = shared.locked();
            loop {
                if state.failure.is_some() || (state.closing && state.queued.is_empty()) {
                    return;
                }
                let waited: Option<Duration> = state.oldest.map(|oldest| oldest.elapsed());
                let due: bool = state.flushing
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
            runtime.block_on(client.report_batch(&batch))
        });
        let mut state = shared.locked();
        match sent {
            Ok(_) => {
                state.queued.drain(..batch.len());
                if state.queued.is_empty() {
                    state.oldest = None;
                }
            }
            Err(unsent) => {
                state.answering = matches!(
                    &unsent,
                    Unsent::Refused(ClientError::Rejected(status))
                        if !matches!(status.as_u16(), 401 | 403 | 410)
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
        unsent => format!("the worker stopped reporting its run: {unsent}"),
    }
}
