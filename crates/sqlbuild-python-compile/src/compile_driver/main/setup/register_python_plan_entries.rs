//! Register the python plan entries functions and classes.

use crate::compile_driver::_helpers::setup::python_plan_entries::build_python_plan_entries;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python plan entries functions and classes.
pub fn register_python_plan_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_python_plan_entries]);
    Ok(())
}
