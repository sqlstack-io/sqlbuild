//! Register the project validation functions and classes.

use crate::discovery::_helpers::project::project_validation::validate_discovered_project_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the project validation functions and classes.
pub fn register_project_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(
            validate_discovered_project_inputs,
            module
        )?],
    )?;
    Ok(())
}
