//! Register the audit progress functions and classes.

use crate::build_progress::main::register_progress_text::write_execution_header_keywords_entry;
use crate::build_progress::models::AuditProgressReporter;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the audit progress functions and classes.
pub fn register_audit_progress(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [write_execution_header_keywords_entry]);
    module.add_class::<AuditProgressReporter>()
}
