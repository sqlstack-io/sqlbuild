//! Register the diff functions and classes.

use crate::compile_driver::_helpers::stages::diff::resolve_diff_model_names;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the diff functions and classes.
pub fn register_diff(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [resolve_diff_model_names]);
    Ok(())
}
