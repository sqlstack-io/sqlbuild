//! Register the python nodes functions and classes.

use crate::authored_values::_helpers::python_nodes::normalize_hook_reads;
use crate::authored_values::_helpers::python_nodes::retry_delay_seconds;
use crate::authored_values::_helpers::python_nodes::retry_policy_exceptions;
use crate::authored_values::_helpers::python_nodes::validate_audit_case;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the python nodes functions and classes.
pub fn register_python_nodes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(retry_policy_exceptions, module)?,
            wrap_pyfunction!(retry_delay_seconds, module)?,
            wrap_pyfunction!(validate_audit_case, module)?,
            wrap_pyfunction!(normalize_hook_reads, module)?,
        ],
    )?;
    Ok(())
}
