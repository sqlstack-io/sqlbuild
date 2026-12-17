//! Register the ledger functions and classes.

use crate::cost_telemetry::_helpers::ledger::read_statement_ledger;
use crate::cost_telemetry::_helpers::ledger::record_statement;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the ledger functions and classes.
pub fn register_ledger(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [record_statement, read_statement_ledger]);
    Ok(())
}
