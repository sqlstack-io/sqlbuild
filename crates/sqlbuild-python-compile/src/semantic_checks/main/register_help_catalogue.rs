//! Register the help catalogue functions and classes.

use crate::semantic_checks::_helpers::recovery::help_catalogue::semantic_help_catalogue;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the help catalogue functions and classes.
pub fn register_help_catalogue(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [semantic_help_catalogue]);
    Ok(())
}
