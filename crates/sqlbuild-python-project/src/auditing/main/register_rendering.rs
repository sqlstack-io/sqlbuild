//! Register the audit SQL rendering entry point.

use crate::auditing::_helpers::render::render_audit_sql_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the audit SQL rendering entry point.
pub fn register_rendering(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(render_audit_sql_keywords_entry, module)?],
    )?;
    Ok(())
}
