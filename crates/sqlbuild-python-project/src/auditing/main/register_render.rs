//! Register the render functions and classes.

use crate::auditing::main::render_audit_sql::render_audit_sql;
use pyo3::prelude::PyResult;
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::python_entry;

/// Render audit SQL from unresolved markers, applying relation overrides first.
#[python_entry("render_audit_sql", request)]
fn render_audit_sql_keywords<'py>(request: Request<'_, 'py>) -> PyResult<String> {
    render_audit_sql(
        &request.get("unresolved_sql")?,
        (
            &request.get("model_locations")?,
            &request.get("seed_locations")?,
            &request.get("source_map")?,
        ),
        request.optional("adapter")?,
        request.optional("relation_overrides")?,
    )
}
