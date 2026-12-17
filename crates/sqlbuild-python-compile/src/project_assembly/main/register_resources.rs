//! Register the resources functions and classes.

use crate::project_assembly::_helpers::resources::sql_syntax_error;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the resources functions and classes.
pub fn register_resources(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [sql_syntax_error]);
    Ok(())
}
