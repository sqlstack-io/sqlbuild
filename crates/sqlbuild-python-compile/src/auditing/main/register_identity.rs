//! Register the identity functions and classes.

use crate::auditing::_helpers::identity::build_audit_gate_identity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the identity functions and classes.
pub fn register_identity(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_audit_gate_identity]);
    Ok(())
}
