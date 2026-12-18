//! Register the native semantic completion functions.

use pyo3::prelude::{Bound, PyModule, PyResult};

use sqlbuild_python_compile::semantic_checks::main::register_help_catalogue::register_help_catalogue;
use sqlbuild_python_compile::semantic_checks::main::register_stage::register_stage;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    register_help_catalogue(module)?;
    register_stage(module)
}
