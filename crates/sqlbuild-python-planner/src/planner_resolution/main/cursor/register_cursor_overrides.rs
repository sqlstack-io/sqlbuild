//! Register the cursor overrides functions and classes.

use crate::planner_resolution::_helpers::cursor::cursor_bounds::apply_typed_cursor_replay_policy_keywords_entry;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::compute_cursor_bounds_entry;
use crate::planner_resolution::_helpers::cursor::cursor_overrides::type_cursor_overrides_of;
use crate::planner_resolution::_helpers::safety::future_safety::resolve_future_cursor_safety_entry;
use crate::planner_resolution::_helpers::safety::maximum_safety::apply_maximum_start_policy_entry;
use crate::planner_resolution::main::safety::maximum_allowed_start::maximum_allowed_start_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor overrides functions and classes.
pub fn register_cursor_overrides(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            apply_maximum_start_policy_entry,
            apply_typed_cursor_replay_policy_keywords_entry,
            compute_cursor_bounds_entry,
            maximum_allowed_start_entry,
            resolve_future_cursor_safety_entry,
            type_cursor_overrides_of
        ]
    );
    Ok(())
}
