//! One model's change and backfill.

use crate::planner_changes::_helpers::detect::model_change;
use crate::planner_changes::models::ModelPass;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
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
pub fn detect_model_changes<'py>(
    (model, snapshot): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (_sql_analysis_enabled, query_change_tracking, full_refresh): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (function_local_hashes, hook_version_hashes): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (expected_version_hash, expected_metadata_json): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    let pass = ModelPass {
        snapshot: snapshot.clone(),
        query_change_tracking: query_change_tracking.is_truthy()?,
        full_refresh: full_refresh.is_truthy()?,
        function_local_hashes: function_local_hashes.clone(),
        hook_version_hashes: hook_version_hashes.clone(),
    };
    model_change(
        &pass,
        model,
        (
            expected_version_hash.clone().extract()?,
            expected_metadata_json.clone().extract()?,
        ),
    )
}
