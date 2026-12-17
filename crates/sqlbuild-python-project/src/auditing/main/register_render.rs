//! Register the render functions and classes.

use crate::auditing::main::render_audit_sql::render_audit_sql;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::Request;

/// Register the render functions and classes.
pub fn register_render(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(render_audit_sql_keywords, module)?)?;
    Ok(())
}

/// Render audit SQL from unresolved markers, applying relation overrides first.
#[pyfunction]
#[pyo3(name = "render_audit_sql", signature = (**request))]
pub(crate) fn render_audit_sql_keywords<'py>(
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<String> {
    let request = Request::new("render_audit_sql", request)?;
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
