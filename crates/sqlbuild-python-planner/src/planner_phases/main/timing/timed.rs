//! Time one planning step.

use crate::planner_phases::_helpers::timing::timings::record;
use crate::planner_phases::main::timing::started_step::started_step;
use std::time::Instant;

/// Run `body`, announcing `step` as it starts and recording its wall time as `step`.
pub fn timed<T>(step: &'static str, body: impl FnOnce() -> T) -> T {
    let started: Instant = started_step(step);
    let result: T = body();
    record(step, started.elapsed().as_secs_f64());
    result
}
