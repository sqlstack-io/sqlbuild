//! Register the runtime target functions and classes.

use crate::compile_outputs::_helpers::runtime_target::write_runtime_target_binding;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the runtime target functions and classes.
pub fn register_runtime_target(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(write_runtime_target_binding, module)?],
    )?;
    Ok(())
}
