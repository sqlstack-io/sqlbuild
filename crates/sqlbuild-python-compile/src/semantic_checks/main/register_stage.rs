//! Register the stage functions and classes.

use crate::semantic_checks::_helpers::session::stage::complete_semantic_project;
use crate::semantic_checks::_helpers::session::stage::semantic_metadata_diagnostics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the stage functions and classes.
pub fn register_stage(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [complete_semantic_project, semantic_metadata_diagnostics]
    );
    Ok(())
}
