//! Register the audit progress functions and classes.

use crate::build_progress::main::register_progress_text::write_execution_header_keywords_entry;
use crate::build_progress::models::AuditProgressReporter;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the audit progress functions and classes.
pub fn register_audit_progress(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(
            write_execution_header_keywords_entry,
            module
        )?],
    )?;
    module.add_class::<AuditProgressReporter>()
}
