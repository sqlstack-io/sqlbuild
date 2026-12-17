//! Register the evaluation functions and classes.

use crate::rules::_helpers::checking::evaluation::run_custom_host_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the evaluation functions and classes.
pub fn register_evaluation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(run_custom_host_json, module)?])?;
    crate::rules::_helpers::checking::rows::register(module)
}
