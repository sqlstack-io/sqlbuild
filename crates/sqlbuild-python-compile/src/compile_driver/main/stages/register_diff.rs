//! Register the diff functions and classes.

use crate::compile_driver::_helpers::stages::diff::resolve_diff_model_names;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the diff functions and classes.
pub fn register_diff(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(resolve_diff_model_names, module)?],
    )?;
    Ok(())
}
