//! Register the outcome objects functions and classes.

use crate::analysis_session::main::dynamic_contract_proof::dynamic_contract_proof;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the outcome objects functions and classes.
pub fn register_outcome_objects(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [dynamic_contract_proof]);
    Ok(())
}
