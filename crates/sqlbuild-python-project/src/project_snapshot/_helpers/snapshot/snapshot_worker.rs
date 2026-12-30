//! A worker interpreter retains the native claim owner; it never opens the control database.

use pyo3::exceptions::PyRuntimeError;
use std::sync::Arc;
use std::time::Duration;

use sqlbuild_orchestration::worker::models::{WorkerClient, WorkerSession};
use sqlbuild_orchestration::worker::types::RunOutbox;

#[derive(Debug)]
pub(crate) struct WorkerOwner {
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) client: WorkerClient,
    pub(crate) session: WorkerSession,
    /// The run's queued lifecycle changes; reporting threads clone it to queue without holding the owner.
    pub(crate) outbox: Arc<RunOutbox>,
    /// How long the worker keeps going while the control server is unreachable.
    pub(crate) grace: Duration,
}

pub(crate) fn unavailable() -> pyo3::PyErr {
    PyRuntimeError::new_err("native run process session is closed or unavailable")
}

impl WorkerOwner {
    /// Send the queued changes while the heartbeat still runs, then stop both.
    pub(crate) fn close(self) {
        drop(self.outbox);
        drop(self.session);
        drop(self.client);
        self.runtime
            .shutdown_timeout(std::time::Duration::from_secs(1));
    }
}
