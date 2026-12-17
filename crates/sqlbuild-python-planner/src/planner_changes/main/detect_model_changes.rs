//! One model's change and backfill.

use crate::planner_changes::_helpers::detect::model_change;
use crate::planner_changes::models::ModelPass;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// One model's change and backfill.
pub fn detect_model_changes<'py>(
    model: &Bound<'py, PyAny>,
    snapshot: &Bound<'py, PyAny>,
    _sql_analysis_enabled: &Bound<'py, PyAny>,
    query_change_tracking: &Bound<'py, PyAny>,
    full_refresh: &Bound<'py, PyAny>,
    function_local_hashes: &Bound<'py, PyAny>,
    hook_version_hashes: &Bound<'py, PyAny>,
    expected_version_hash: &Bound<'py, PyAny>,
    expected_metadata_json: &Bound<'py, PyAny>,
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
