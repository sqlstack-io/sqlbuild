//! Register the renames functions and classes.

use crate::planner_changes::_helpers::renames::origin_reference_names_of;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the renames functions and classes.
pub fn register_renames(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [origin_reference_names_of]);
    Ok(())
}
