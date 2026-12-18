//! Register the identity functions and classes.

use crate::auditing::_helpers::identity::build_audit_gate_identity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the identity functions and classes.
pub fn register_identity(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_audit_gate_identity, module)?],
    )?;
    Ok(())
}
