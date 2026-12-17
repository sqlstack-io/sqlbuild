//! Register the hashing functions and classes.

use crate::planner_identity::_helpers::baselined_model_definition_hash::baselined_model_definition_hash;
use crate::planner_identity::main::model_definition_hash::model_definition_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the hashing functions and classes.
pub fn register_hashing(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(model_definition_hash, module)?,
            wrap_pyfunction!(baselined_model_definition_hash, module)?,
        ],
    )?;
    Ok(())
}
