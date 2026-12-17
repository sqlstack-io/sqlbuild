//! Register the stage functions and classes.

use crate::semantic_checks::_helpers::session::stage::complete_semantic_project;
use crate::semantic_checks::_helpers::session::stage::semantic_metadata_diagnostics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the stage functions and classes.
pub fn register_stage(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(complete_semantic_project, module)?,
            wrap_pyfunction!(semantic_metadata_diagnostics, module)?,
        ],
    )?;
    Ok(())
}
