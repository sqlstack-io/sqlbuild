//! Register the contract compare functions and classes.

use crate::refactor::_helpers::contract_compare::compare_contract_evidence;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the contract compare functions and classes.
pub fn register_contract_compare(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(compare_contract_evidence, module)?],
    )?;
    Ok(())
}
