//! Register the cursor ranges functions and classes.

use crate::planner_resolution::_helpers::cursor::cursor_ranges::compute_microbatch_range;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::compute_plan_cursor_bounds;
use crate::planner_resolution::_helpers::cursor::cursor_ranges::resolve_cursor_overrides;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor ranges functions and classes.
pub fn register_cursor_ranges(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            compute_plan_cursor_bounds,
            compute_microbatch_range,
            resolve_cursor_overrides
        ]
    );
    Ok(())
}
