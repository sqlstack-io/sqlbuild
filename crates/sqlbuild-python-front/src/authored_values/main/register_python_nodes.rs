//! Register the python nodes functions and classes.

use crate::authored_values::_helpers::python_nodes::normalize_hook_reads;
use crate::authored_values::_helpers::python_nodes::retry_delay_seconds;
use crate::authored_values::_helpers::python_nodes::retry_policy_exceptions;
use crate::authored_values::_helpers::python_nodes::validate_audit_case;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python nodes functions and classes.
pub fn register_python_nodes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            retry_policy_exceptions,
            retry_delay_seconds,
            validate_audit_case,
            normalize_hook_reads
        ]
    );
    Ok(())
}
