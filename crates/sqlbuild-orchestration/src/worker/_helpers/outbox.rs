//! A run's ordered change queue: build threads add to it, one sender thread posts it in batches.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::AtomicBool;
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::runs::models::RunChangeRequest;
use crate::worker::constants::{
    CHANGE_OPENING_CHARS, OUTBOX_BATCH_CHANGES, OUTBOX_BATCH_WINDOW, OUTBOX_QUEUED_CHANGES,
};
use crate::worker::errors::WorkerError;
use crate::worker::main::retry_through_outage::retry_through_outage;
use crate::worker::models::{
    Admission, EmittedChange, OutboxShared, OutboxState, RunOutbox, Unsent, WorkerClient,
};
use dagnet_api::api::errors::ClientError;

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

impl OutboxState {
    /// How `request` enters the queue: a new event ID is recorded at the next position; the same content under a queued ID is a duplicate, and other content under it a conflict, both naming the first one's position; a conflict also carries the opening of its own content.
    pub(crate) fn admit(&mut self, request: &RunChangeRequest) -> Admission {
        let content: String = serde_json::to_string(&request.change).unwrap_or_default();
        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        let digest: u64 = hasher.finish();
        match self.emitted.get(&request.event_id) {
            Some(first) if first.digest == digest => Admission::Duplicate {
                position: first.position,
            },
            Some(first) => Admission::Conflict {
                position: first.position,
                content: content.chars().take(CHANGE_OPENING_CHARS).collect(),
            },
            None => {
                self.emitted.insert(
                    request.event_id,
                    EmittedChange {
                        position: self.pushed + 1,
                        digest,
                    },
                );
                Admission::New
            }
        }
    }
}

impl RunOutbox {
    /// Queue `request` after every earlier change. Waits only while the queue is full; fails once sending has stopped, with why. The same change queued again is dropped as a retry; other content under a queued event ID fails, and the first is kept.
    pub fn push(&self, request: RunChangeRequest) -> Result<(), WorkerError> {
        drop(self.enqueue(request)?);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Queue `request` and wait until the server has it, so what follows, such as a node's first write, is on record while the server answers; while the server is unreachable this doesn't wait, and the build goes on. Fails once sending has stopped, with why.
    pub fn confirm(&self, request: RunChangeRequest) -> Result<(), WorkerError> {
        let (mut state, position) = self.enqueue(request)?;
        state.confirming += 1;
        self.shared.wake.notify_all();
        while state.failure.is_none() && state.acknowledged < position && !state.waiting_out {
            state = self.shared.wait(state, None);
        }
        state.confirming -= 1;
        match &state.failure {
            Some(failure) => Err(WorkerError::Unreported(failure.clone())),
            None => Ok(()),
        }
    }

    /// The locked queue with `request` at its end, and that change's position among every change ever queued.
    fn enqueue(
        &self,
        request: RunChangeRequest,
    ) -> Result<(MutexGuard<'_, OutboxState>, u64), WorkerError> {
        let mut state = self.shared.locked();
        while state.failure.is_none() && state.queued.len() >= OUTBOX_QUEUED_CHANGES {
            state = self.shared.wait(state, None);
        }
        if let Some(failure) = &state.failure {
            return Err(WorkerError::Unreported(failure.clone()));
        }
        match state.admit(&request) {
            Admission::New => {}
            Admission::Duplicate { position } => return Ok((state, position)),
            Admission::Conflict { position, content } => {
                return Err(WorkerError::ConflictingChange {
                    event_id: request.event_id,
                    position,
                    content,
                });
            }
        }
        state.oldest.get_or_insert_with(Instant::now);
        state.queued.push_back(request);
        state.pushed += 1;
        let position: u64 = state.pushed;
        Ok((state, position))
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
            let answer = runtime.block_on(client.report_batch(&batch));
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
