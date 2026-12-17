//! Register the detect functions and classes.

use crate::planner_changes::_helpers::detect::detect_changes_of;
use crate::planner_changes::_helpers::detect::schema_changes;
use crate::planner_changes::main::detect_model_changes::detect_model_changes;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// One model's change and backfill.
#[pyo3::pyfunction]
#[pyo3(name = "detect_model_changes", signature = (**options))]
fn detect_model_changes_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "detect_model_changes",
            options,
            (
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
            ),
        )?;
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
    module.add_function(wrap_pyfunction!(detect_model_changes_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(schema_changes, module)?)
}
