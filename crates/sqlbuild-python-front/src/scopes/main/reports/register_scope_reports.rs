//! Register the scope reports functions and classes.

use crate::scopes::_helpers::reports::scope_reports::browse_scope_folders_binding;
use crate::scopes::_helpers::reports::scope_reports::explain_scope_declaration_binding;
use crate::scopes::_helpers::reports::scope_reports::list_scope_declarations_binding;
use crate::scopes::_helpers::reports::scope_reports::metadata_projection;
use crate::scopes::_helpers::reports::scope_reports::query_scope_report_binding;
use crate::scopes::main::reports::scope_move_preview::scope_move_preview;
use crate::scopes::main::reports::serialize_scope_report::serialize_scope_report;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope reports functions and classes.
pub fn register_scope_reports(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            query_scope_report_binding,
            explain_scope_declaration_binding,
            browse_scope_folders_binding,
            list_scope_declarations_binding,
            scope_move_preview,
            serialize_scope_report,
            metadata_projection
        ]
    );
    Ok(())
}
