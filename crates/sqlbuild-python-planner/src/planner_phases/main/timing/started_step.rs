//! Start one planning step that its caller times.

use crate::planner_phases::_helpers::timing::timings::announce;
use std::time::Instant;

/// Announce `step` to this thread's step listener, if one is held, and return when it started.
#[inline]
pub fn started_step(step: &str) -> Instant {
    announce(step);
    Instant::now()
}
