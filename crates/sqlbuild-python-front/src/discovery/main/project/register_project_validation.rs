//! Register the project validation functions and classes.

use crate::discovery::_helpers::project::project_validation::validate_discovered_project_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the project validation functions and classes.
pub fn register_project_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [validate_discovered_project_inputs]);
    Ok(())
}
