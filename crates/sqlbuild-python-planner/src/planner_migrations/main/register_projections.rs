//! Register the projections functions and classes.

use crate::planner_migrations::_helpers::projections::query_shapes::parse_query_shape;
use crate::planner_migrations::_helpers::projections::query_shapes::renames_explain_change;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Whether output renaming explains the whole query change.
#[pyo3::pyfunction]
#[pyo3(name = "renames_explain_change", signature = (**options))]
fn renames_explain_change_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<bool> {
    let arguments = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "renames_explain_change",
        options,
        (&["previous", "current", "renames", "input_columns"], &[]),
    )?;
    renames_explain_change(
        &arguments.value("previous")?,
        &arguments.value("current")?,
        &arguments.value("renames")?,
        &arguments.value("input_columns")?,
    )
}

/// Register the projections functions and classes.
pub fn register_projections(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(parse_query_shape, module)?)?;
    module.add_function(wrap_pyfunction!(renames_explain_change_keywords, module)?)
}
