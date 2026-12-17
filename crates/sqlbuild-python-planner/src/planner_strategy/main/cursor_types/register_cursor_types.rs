//! Register the cursor types functions and classes.

use crate::planner_strategy::_helpers::cursor_types::check_cursor_type_consistency;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the cursor types functions and classes.
pub fn register_cursor_types(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(check_cursor_type_consistency, module)?],
    )?;
    Ok(())
}
