//! Register the footer functions and classes.

use crate::build_progress::_helpers::footer::format_build_footer;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the footer functions and classes.
pub fn register_footer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [format_build_footer]);
    Ok(())
}
