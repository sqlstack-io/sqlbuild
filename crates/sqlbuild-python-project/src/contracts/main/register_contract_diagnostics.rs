//! Register the contract diagnostics functions and classes.

use crate::contracts::_helpers::contract_diagnostics::evaluate_model_contracts;
use crate::contracts::main::promotion_conflict_diagnostics::promotion_conflict_diagnostics;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the contract diagnostics functions and classes.
pub fn register_contract_diagnostics(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [evaluate_model_contracts, promotion_conflict_diagnostics]
    );
    Ok(())
}
