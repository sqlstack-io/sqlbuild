//! The planning steps recorded on this thread for one plan command.

use crate::planner_phases::constants::OTHER;
use crate::planner_phases::models::PlanTimings;
use std::cell::{Cell, RefCell};
use std::time::Instant;

thread_local! {
    pub(crate) static STEPS: RefCell<Option<Vec<(&'static str, f64)>>> = const { RefCell::new(None) };
    pub(crate) static LISTENER: Cell<Option<fn(&str)>> = const { Cell::new(None) };
    pub(crate) static STOP_MARKER: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
}

/// Whether the plan on this thread was asked to stop: its stop marker, if it has one, exists.
pub(crate) fn stop_requested() -> bool {
    STOP_MARKER.with(|marker| {
        marker
            .borrow()
            .as_deref()
            .is_some_and(std::path::Path::exists)
    })
}

/// Tell this thread's step listener, if one is held, that `step` has started.
pub(crate) fn announce(step: &str) {
    if let Some(listener) = LISTENER.get() {
        listener(step);
    }
}

/// Announce `step` to this thread's step listener, if one is held, and return when it started; `None`, announcing nothing, when the plan was asked to stop before `step`.
pub(crate) fn started_step(step: &str) -> Option<Instant> {
    if stop_requested() {
        return None;
    }
    announce(step);
    Some(Instant::now())
}

/// `recorded` steps within `total_seconds`, with `Other` added as what they leave uncovered.
pub(crate) fn timings_of(
    mut recorded: Vec<(&'static str, f64)>,
    total_seconds: f64,
) -> PlanTimings {
    let covered: f64 = recorded.iter().map(|(_, seconds)| seconds).sum();
    recorded.push((OTHER, (total_seconds - covered).max(0.0)));
    PlanTimings {
        total_seconds,
        steps: recorded,
    }
}

/// Add `seconds` to `step` for the plan command collecting on this thread, if one is.
pub(crate) fn record(step: &'static str, seconds: f64) {
    STEPS.with(|steps| {
        if let Some(steps) = steps.borrow_mut().as_mut() {
            match steps.iter_mut().find(|(name, _)| *name == step) {
                Some((_, total)) => *total += seconds,
                None => steps.push((step, seconds)),
            }
        }
    });
}
