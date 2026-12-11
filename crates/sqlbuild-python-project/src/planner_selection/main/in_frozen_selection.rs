//! Whether the running command plans or executes a frozen selection.

use crate::planner_selection::_helpers::past_runs;

/// Whether the running command plans or executes a frozen selection, whose job's own selectors can name audits.
#[must_use]
pub fn in_frozen_selection() -> bool {
    past_runs::in_frozen_selection()
}
