//! Time one planning step.

use crate::planner_phases::_helpers::timing::timings::record;
use crate::planner_phases::main::timing::checked_step::checked_step;
use pyo3::PyErr;
use std::time::Instant;

/// Run `body`, announcing `step` as it starts and recording its wall time as `step`; a plan asked to stop ends before it instead.
pub fn timed<T, E: From<PyErr>>(
    step: &'static str,
    body: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let started: Instant = checked_step(step)?;
    let result = body();
    record(step, started.elapsed().as_secs_f64());
    result
}
