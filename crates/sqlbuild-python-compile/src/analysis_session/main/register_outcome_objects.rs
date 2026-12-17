//! Register the outcome objects functions and classes.

use crate::analysis_session::main::dynamic_contract_proof::dynamic_contract_proof;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the outcome objects functions and classes.
pub fn register_outcome_objects(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(dynamic_contract_proof, module)?])?;
    Ok(())
}
