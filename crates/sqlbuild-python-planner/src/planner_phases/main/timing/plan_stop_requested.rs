//! Whether the plan on this thread was asked to stop.

use crate::planner_phases::_helpers::timing::timings::stop_requested;

/// Whether the plan on this thread was asked to stop: its stop marker, if it has one, exists.
pub fn plan_stop_requested() -> bool {
    stop_requested()
}
