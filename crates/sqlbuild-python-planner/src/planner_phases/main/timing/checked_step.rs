//! Start one planning step unless the plan was asked to stop.

use pyo3::PyResult;
use pyo3::exceptions::PyRuntimeError;
use std::time::Instant;

use crate::planner_phases::_helpers::timing::timings::stop_requested;
use crate::planner_phases::main::timing::started_step::started_step;

/// `started_step`, or the error that ends the plan when it was asked to stop before `step`.
pub fn checked_step(step: &str) -> PyResult<Instant> {
    if stop_requested() {
        return Err(PyRuntimeError::new_err(
            "The plan stopped: its server stopped waiting for it",
        ));
    }
    Ok(started_step(step))
}
