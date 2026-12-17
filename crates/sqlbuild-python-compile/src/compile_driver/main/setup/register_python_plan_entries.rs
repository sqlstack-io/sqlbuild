//! Register the python plan entries functions and classes.

use crate::compile_driver::_helpers::setup::python_plan_entries::build_python_plan_entries;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the python plan entries functions and classes.
pub fn register_python_plan_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(build_python_plan_entries, module)?)
}
