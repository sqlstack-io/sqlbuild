//! Register the columns functions and classes.

use crate::planner_migrations::_helpers::column::columns::identical_renames;
use crate::planner_migrations::_helpers::column::columns::rename_hints;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Explicit migration hints for newly added columns resembling removed live columns.
#[pyo3::pyfunction]
#[pyo3(name = "rename_hints", signature = (**options))]
fn rename_hints_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyTuple>> {
    let arguments = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "rename_hints",
        options,
        (
            &[
                "model_name",
                "previous",
                "current",
                "excluded",
                "live_columns",
            ],
            &[],
        ),
    )?;
    rename_hints(
        &arguments.value("model_name")?,
        (&arguments.value("previous")?, &arguments.value("current")?),
        (
            &arguments.value("excluded")?,
            &arguments.value("live_columns")?,
        ),
    )
}

/// Unique automatic column renames whose full query change is explained.
#[pyo3::pyfunction]
#[pyo3(name = "identical_renames", signature = (**options))]
fn identical_renames_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyTuple>> {
    let arguments = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "identical_renames",
        options,
        (
            &[
                "previous",
                "current",
                "excluded",
                "declared",
                "input_columns",
            ],
            &[],
        ),
    )?;
    identical_renames(
        (&arguments.value("previous")?, &arguments.value("current")?),
        (&arguments.value("excluded")?, &arguments.value("declared")?),
        &arguments.value("input_columns")?,
    )
}

/// Register the columns functions and classes.
pub fn register_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(identical_renames_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(rename_hints_keywords, module)?)
}
