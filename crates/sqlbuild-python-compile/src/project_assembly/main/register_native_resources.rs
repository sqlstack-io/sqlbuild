//! Register the native resources functions and classes.

use crate::project_assembly::main::assemble_native_project_resources::assemble_native_project_resources;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the native resources functions and classes.
pub fn register_native_resources(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(assemble_native_project_resources, module)?],
    )?;
    Ok(())
}
