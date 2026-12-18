//! Register the ledger functions and classes.

use crate::cost_telemetry::_helpers::ledger::read_statement_ledger;
use crate::cost_telemetry::_helpers::ledger::record_statement;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the ledger functions and classes.
pub fn register_ledger(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(record_statement, module)?,
            wrap_pyfunction!(read_statement_ledger, module)?,
        ],
    )?;
    Ok(())
}
