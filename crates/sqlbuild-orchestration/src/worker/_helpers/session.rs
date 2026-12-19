//! The execution owner drains its heartbeat before worker runtime teardown.

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

use crate::lost_runs::models::Takeover;
use crate::worker::constants::{CONTROL_GRACE_VARIABLE, MAX_CONTROL_GRACE, MIN_LOST_CONTROL_GRACE};
use crate::worker::models::HeartbeatResponse;
use crate::worker::models::WorkerSession;
use crate::worker::types::{KnownTakeovers, WaitingNodes};
use dagnet_worker::worker::main::spoken::spoken;

impl WorkerSession {
    /// Cancellation and credential revocation are monotonic for one pinned worker invocation.
    #[must_use]
    pub fn cancel_requested(&self) -> bool {
        self.cancel_requested.load(Ordering::Acquire)
    }

    /// Set once no heartbeat has reached the server for the grace period; requests waiting out the outage give up then.
    #[must_use]
    pub fn control_lost(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        std::sync::Arc::clone(&self.control_lost)
    }

    /// Why the worker stopped its statements on its own: no heartbeat reached the server for its grace period. `None` while the server has heard from it.
    #[must_use]
    pub fn lost_control(&self) -> Option<String> {
        self.control_lost.load(Ordering::Acquire).then(|| {
            format!(
                "no heartbeat reached the control server for {}, the worker's grace period ({CONTROL_GRACE_VARIABLE}), so the worker stopped its statements and started no more nodes",
                spoken(&self.grace)
            )
        })
    }

    /// The most cancel grace a Python step gets once the worker lost its server: enough to stop before the server's silence limit releases the run's claims. `None` while the server hears from it.
    #[must_use]
    pub fn lost_control_grace(&self) -> Option<std::time::Duration> {
        self.lost_contact
            .get()
            .map(|contact| lost_control_grace(contact.elapsed()))
    }

    /// The nodes other runs held at the latest heartbeat.
    #[must_use]
    pub fn waiting_nodes(&self) -> BTreeSet<String> {
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The ended runs whose statements may still write `node`, which the run must stop before writing it.
    #[must_use]
    pub fn takeovers_of(&self, node: &str) -> Vec<Takeover> {
        self.takeovers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .filter(|takeover| takeover.node_keys.contains(node))
            .cloned()
            .collect()
    }

    /// Take what a heartbeat sent outside the session's own loop.
    pub fn observe(&self, heartbeat: HeartbeatResponse) {
        observe(
            (&self.cancel_requested, &self.waiting_nodes, &self.takeovers),
            heartbeat,
        );
    }
}

/// Cancellation only ever turns on; waits only ever shrink, so a stale response grants nothing back. A granted node's takeovers are recorded before its wait ends.
pub(crate) fn observe(
    (cancelled, waiting, takeovers): (
        &std::sync::atomic::AtomicBool,
        &WaitingNodes,
        &KnownTakeovers,
    ),
    heartbeat: HeartbeatResponse,
) {
    if heartbeat.cancel_requested {
        cancelled.store(true, Ordering::Release);
    }
    {
        let mut known = takeovers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for takeover in heartbeat.takeovers {
            match known.get_mut(&takeover.run_id) {
                Some(recorded) => recorded.node_keys.extend(takeover.node_keys),
                None => {
                    known.insert(takeover.run_id, takeover);
                }
            }
        }
    }
    waiting
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|node| heartbeat.waiting_nodes.contains(node));
}

impl Drop for WorkerSession {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The most grace a worker that lost its server `silent_for` after its last heartbeat gives its Python steps, so they stop before the server's silence limit releases the run's claims; never under `MIN_LOST_CONTROL_GRACE`.
#[must_use]
pub(crate) fn lost_control_grace(silent_for: std::time::Duration) -> std::time::Duration {
    MAX_CONTROL_GRACE
        .saturating_sub(silent_for)
        .max(MIN_LOST_CONTROL_GRACE)
}
