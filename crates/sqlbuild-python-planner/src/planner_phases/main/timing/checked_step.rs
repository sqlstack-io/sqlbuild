//! Start one planning step unless the plan was asked to stop.

use pyo3::PyResult;
use pyo3::exceptions::PyRuntimeError;
use std::time::Instant;

use crate::planner_phases::_helpers::timing::timings::{announce, stop_requested};

/// Announce `step` to this thread's step listener, if one is held, and return when it started; or the error that ends the plan when it was asked to stop before `step`.
pub fn checked_step(step: &str) -> PyResult<Instant> {
    if stop_requested() {
        return Err(PyRuntimeError::new_err(
            "The plan stopped: its server stopped waiting for it",
        ));
    }
    announce(step);
    Ok(Instant::now())
}
