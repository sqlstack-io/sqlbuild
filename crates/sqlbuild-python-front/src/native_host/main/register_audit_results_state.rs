//! Register the audit results state functions and classes.

use crate::native_host::_helpers::audit_results_state::build_audit_results_prune_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the audit results state functions and classes.
pub fn register_audit_results_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_audit_results_prune_sql, module)?],
    )?;
    Ok(())
}
