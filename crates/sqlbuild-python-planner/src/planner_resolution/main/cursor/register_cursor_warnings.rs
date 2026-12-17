//! Register the cursor warnings functions and classes.

use crate::planner_resolution::_helpers::cursor::cursor_warnings::future_cursor_cap_warning;
use crate::planner_resolution::_helpers::cursor::cursor_warnings::maximum_start_cap_warning;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the cursor warnings functions and classes.
pub fn register_cursor_warnings(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [future_cursor_cap_warning, maximum_start_cap_warning]
    );
    Ok(())
}
