//! Register the contract edits functions and classes.

use crate::refactor::main::edit_contract_model::edit_contract_model;
use crate::refactor::main::edit_contract_source::edit_contract_source;
use crate::refactor::main::remaining_contract_findings::remaining_contract_findings;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the contract edits functions and classes.
pub fn register_contract_edits(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            edit_contract_model,
            edit_contract_source,
            remaining_contract_findings
        ]
    );
    Ok(())
}
