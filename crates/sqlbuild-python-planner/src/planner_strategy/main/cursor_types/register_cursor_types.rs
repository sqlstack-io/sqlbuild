//! Register the cursor types functions and classes.

use crate::planner_strategy::_helpers::cursor_types::check_cursor_type_consistency;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor types functions and classes.
pub fn register_cursor_types(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [check_cursor_type_consistency]);
    Ok(())
}
