//! Register the evaluation functions and classes.

use crate::rules::_helpers::checking::evaluation::run_custom_host_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the evaluation functions and classes.
pub fn register_evaluation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [run_custom_host_json]);
    crate::rules::_helpers::checking::rows::register(module)
}
