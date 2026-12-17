//! Register the schema audits functions and classes.

use crate::auditing::_helpers::schema_audits::parse_audit_instances;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the schema audits functions and classes.
pub fn register_schema_audits(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(parse_audit_instances, module)?])?;
    Ok(())
}
