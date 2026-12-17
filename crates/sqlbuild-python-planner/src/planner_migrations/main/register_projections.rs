//! Register the projections functions and classes.

use crate::planner_migrations::_helpers::projections::query_shapes::parse_query_shape;
use crate::planner_migrations::_helpers::projections::query_shapes::renames_explain_change;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Whether output renaming explains the whole query change.
#[python_entry("renames_explain_change", keywords = (&["previous", "current", "renames", "input_columns"], &[]))]
fn renames_explain_change_keywords<'py>(arguments: KeywordArguments<'py>) -> pyo3::PyResult<bool> {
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
    Ok(())
}
