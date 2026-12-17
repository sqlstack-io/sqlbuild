//! Register the contract diagnostics functions and classes.

use crate::contracts::_helpers::contract_diagnostics::evaluate_model_contracts;
use crate::contracts::main::promotion_conflict_diagnostics::promotion_conflict_diagnostics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the contract diagnostics functions and classes.
pub fn register_contract_diagnostics(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(evaluate_model_contracts, module)?,
            wrap_pyfunction!(promotion_conflict_diagnostics, module)?,
        ],
    )?;
    Ok(())
}
