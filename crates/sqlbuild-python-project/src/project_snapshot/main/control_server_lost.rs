//! Whether an error is the worker losing its control server, which the worker has already explained.

use pyo3::{PyErr, Python};

use crate::project_snapshot::_helpers::snapshot::exception_types::ControlServerLost;

/// Whether `error` says the worker lost its control server; the worker printed why on stderr, so callers raise no traceback.
#[must_use]
pub fn control_server_lost(py: Python<'_>, error: &PyErr) -> bool {
    error.is_instance_of::<ControlServerLost>(py)
}
