//! Register the runtime identity functions and classes.

use crate::compile_command::_helpers::invocation::runtime_identity::interpreter_identity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the runtime identity functions and classes.
pub fn register_runtime_identity(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(interpreter_identity, module)?])?;
    Ok(())
}
