//! Register the runtime target functions and classes.

use crate::compile_outputs::_helpers::runtime_target::write_runtime_target_binding;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the runtime target functions and classes.
pub fn register_runtime_target(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [write_runtime_target_binding]);
    Ok(())
}
