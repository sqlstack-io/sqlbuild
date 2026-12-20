//! A run's ordered change queue: build threads add to it, one sender thread posts it in batches.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::worker::constants::{CHANGE_OPENING_CHARS, OUTBOX_QUEUED_CHANGES};
use crate::worker::errors::OutboxError;
use crate::worker::models::{Admission, EmittedChange, Outbox, OutboxShared, OutboxState};
use crate::worker::types::OutboxChange;

impl<C> OutboxShared<C> {
    pub(crate) fn locked(&self) -> MutexGuard<'_, OutboxState<C>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn wait<'a>(
        &self,
        state: MutexGuard<'a, OutboxState<C>>,
        timeout: Option<Duration>,
    ) -> MutexGuard<'a, OutboxState<C>> {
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

impl<C: OutboxChange> OutboxState<C> {
    /// How `request` enters the queue: a new event ID is recorded at the next position; the same content under a queued ID is a duplicate, and other content under it a conflict, both naming the first one's position; a conflict also carries the opening of its own content.
    pub(crate) fn admit(&mut self, request: &C) -> Admission {
        let content: String = request.content();
        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        let digest: u64 = hasher.finish();
        match self.emitted.get(&request.event_id()) {
            Some(first) if first.digest == digest => Admission::Duplicate {
                position: first.position,
            },
            Some(first) => Admission::Conflict {
                position: first.position,
                content: content.chars().take(CHANGE_OPENING_CHARS).collect(),
            },
            None => {
                self.emitted.insert(
                    request.event_id(),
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

impl<C: OutboxChange> Outbox<C> {
    /// Queue `request` after every earlier change. Waits only while the queue is full; fails once sending has stopped, with why. The same change queued again is dropped as a retry; other content under a queued event ID fails, and the first is kept.
    pub fn push(&self, request: C) -> Result<(), OutboxError> {
        drop(self.enqueue(request)?);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Queue `request` and wait until the server has it, so what follows, such as a node's first write, is on record while the server answers; while the server is unreachable this doesn't wait, and the build goes on. Fails once sending has stopped, with why.
    pub fn confirm(&self, request: C) -> Result<(), OutboxError> {
        let (mut state, position) = self.enqueue(request)?;
        state.confirming += 1;
        self.shared.wake.notify_all();
        while state.failure.is_none() && state.acknowledged < position && !state.waiting_out {
            state = self.shared.wait(state, None);
        }
        state.confirming -= 1;
        match &state.failure {
            Some(failure) => Err(OutboxError::Unreported(failure.clone())),
            None => Ok(()),
        }
    }

    /// The locked queue with `request` at its end, and that change's position among every change ever queued.
    fn enqueue(&self, request: C) -> Result<(MutexGuard<'_, OutboxState<C>>, u64), OutboxError> {
        let mut state = self.shared.locked();
        while state.failure.is_none() && state.queued.len() >= OUTBOX_QUEUED_CHANGES {
            state = self.shared.wait(state, None);
        }
        if let Some(failure) = &state.failure {
            return Err(OutboxError::Unreported(failure.clone()));
        }
        match state.admit(&request) {
            Admission::New => {}
            Admission::Duplicate { position } => return Ok((state, position)),
            Admission::Conflict { position, content } => {
                return Err(OutboxError::ConflictingChange {
                    event_id: request.event_id(),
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
}

impl<C> Outbox<C> {
    /// An empty outbox whose sender thread `spawn` starts, given the queue it posts from, such as through `send_changes`.
    pub fn open<E>(
        spawn: impl FnOnce(Arc<OutboxShared<C>>) -> Result<std::thread::JoinHandle<()>, E>,
    ) -> Result<Self, E> {
        let shared: Arc<OutboxShared<C>> = Arc::default();
        let sender = spawn(Arc::clone(&shared))?;
        Ok(Self {
            shared,
            sender: Some(sender),
        })
    }

    /// The changes the server hasn't acknowledged yet, oldest first.
    pub fn queued(&self) -> Vec<C>
    where
        C: Clone,
    {
        self.shared.locked().queued.iter().cloned().collect()
    }

    /// Wait until the server has acknowledged every queued change; fails if sending stopped first.
    pub fn drain(&self) -> Result<(), OutboxError> {
        let mut state = self.shared.locked();
        state.flushing = true;
        self.shared.wake.notify_all();
        while state.failure.is_none() && !state.queued.is_empty() {
            state = self.shared.wait(state, None);
        }
        state.flushing = false;
        match &state.failure {
            Some(failure) => Err(OutboxError::Unreported(failure.clone())),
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

impl<C> Drop for Outbox<C> {
    fn drop(&mut self) {
        self.stop();
    }
}
