//! Register the cursor overrides functions and classes.

use crate::planner_resolution::_helpers::cursor::cursor_bounds::apply_typed_cursor_replay_policy_keywords_entry;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::compute_cursor_bounds_entry;
use crate::planner_resolution::_helpers::cursor::cursor_overrides::type_cursor_overrides_of;
use crate::planner_resolution::_helpers::safety::future_safety::resolve_future_cursor_safety_entry;
use crate::planner_resolution::_helpers::safety::maximum_safety::apply_maximum_start_policy_entry;
use crate::planner_resolution::main::safety::maximum_allowed_start::maximum_allowed_start_entry;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the cursor overrides functions and classes.
pub fn register_cursor_overrides(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(apply_maximum_start_policy_entry, module)?)?;
    module.add_function(wrap_pyfunction!(
        apply_typed_cursor_replay_policy_keywords_entry,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(compute_cursor_bounds_entry, module)?)?;
    module.add_function(wrap_pyfunction!(maximum_allowed_start_entry, module)?)?;
    module.add_function(wrap_pyfunction!(
        resolve_future_cursor_safety_entry,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(type_cursor_overrides_of, module)?)
}
