//! Register the detect functions and classes.

use crate::planner_changes::_helpers::detect::detect_changes_of;
use crate::planner_changes::_helpers::detect::schema_changes;
use crate::planner_changes::main::detect_model_changes::detect_model_changes;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const DETECT_MODEL_CHANGES_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model",
        "snapshot",
        "sql_analysis_enabled",
        "query_change_tracking",
        "full_refresh",
    ],
    &[
        "function_local_hashes",
        "hook_version_hashes",
        "expected_version_hash",
        "expected_metadata_json",
    ],
);

/// One model's change and backfill.
#[python_entry("detect_model_changes", keywords = DETECT_MODEL_CHANGES_OPTIONS)]
fn detect_model_changes_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    detect_model_changes(
        (&arguments.value("model")?, &arguments.value("snapshot")?),
        (
            &arguments.value("sql_analysis_enabled")?,
            &arguments.value("query_change_tracking")?,
            &arguments.value("full_refresh")?,
        ),
        (
            &arguments.value("function_local_hashes")?,
            &arguments.value("hook_version_hashes")?,
        ),
        (
            &arguments.value("expected_version_hash")?,
            &arguments.value("expected_metadata_json")?,
        ),
    )
}

/// Register the detect functions and classes.
pub fn register_detect(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(detect_changes_of, module)?)?;
    module.add_function(wrap_pyfunction!(schema_changes, module)?)
}
