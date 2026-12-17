//! Register the renames functions and classes.

use crate::planner_changes::_helpers::renames::origin_reference_names_of;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the renames functions and classes.
pub fn register_renames(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(origin_reference_names_of, module)?],
    )?;
    Ok(())
}
