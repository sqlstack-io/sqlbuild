//! Register the contract compare functions and classes.

use crate::refactor::_helpers::contract_compare::compare_contract_evidence;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the contract compare functions and classes.
pub fn register_contract_compare(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [compare_contract_evidence]);
    Ok(())
}
