//! Start one planning step unless the plan was asked to stop.

use pyo3::PyResult;
use pyo3::exceptions::PyRuntimeError;
use std::time::Instant;

use crate::planner_phases::_helpers::timing::timings::started_step;

/// [`started_step`], with the error that ends the plan when it was asked to stop before `step`.
pub fn checked_step(step: &str) -> PyResult<Instant> {
    started_step(step).ok_or_else(|| {
        PyRuntimeError::new_err("The plan stopped: its server stopped waiting for it")
    })
}
