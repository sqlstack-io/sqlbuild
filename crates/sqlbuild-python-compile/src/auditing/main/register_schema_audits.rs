//! Register the schema audits functions and classes.

use crate::auditing::_helpers::schema_audits::parse_audit_instances;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the schema audits functions and classes.
pub fn register_schema_audits(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [parse_audit_instances]);
    Ok(())
}
