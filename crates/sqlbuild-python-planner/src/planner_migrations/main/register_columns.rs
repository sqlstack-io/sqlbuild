//! Register the columns functions and classes.

use crate::planner_migrations::_helpers::column::columns::identical_renames;
use crate::planner_migrations::_helpers::column::columns::rename_hints;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const RENAME_HINTS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model_name",
        "previous",
        "current",
        "excluded",
        "live_columns",
    ],
    &[],
);

/// Explicit migration hints for newly added columns resembling removed live columns.
#[python_entry("rename_hints", keywords = RENAME_HINTS_OPTIONS)]
fn rename_hints_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyTuple>> {
    rename_hints(
        &arguments.value("model_name")?,
        (&arguments.value("previous")?, &arguments.value("current")?),
        (
            &arguments.value("excluded")?,
            &arguments.value("live_columns")?,
        ),
    )
}

const IDENTICAL_RENAMES_OPTIONS: (&[&str], &[&str]) = (
    &[
        "previous",
        "current",
        "excluded",
        "declared",
        "input_columns",
    ],
    &[],
);

/// Unique automatic column renames whose full query change is explained.
#[python_entry("identical_renames", keywords = IDENTICAL_RENAMES_OPTIONS)]
fn identical_renames_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyTuple>> {
    identical_renames(
        (&arguments.value("previous")?, &arguments.value("current")?),
        (&arguments.value("excluded")?, &arguments.value("declared")?),
        &arguments.value("input_columns")?,
    )
}
