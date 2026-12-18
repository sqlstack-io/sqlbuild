//! Register the reuse attempt functions and classes.

use crate::compile_command::_helpers::invocation::reuse_attempt::attempt_compile_reuse;
use crate::compile_command::main::invocation::run_compile::run_compile;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the reuse attempt functions and classes.
pub fn register_reuse_attempt(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(attempt_compile_reuse, module)?,
            wrap_pyfunction!(run_compile, module)?,
        ],
    )?;
    Ok(())
}
