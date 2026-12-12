//! Build result text.

use crate::build_progress::models::BuildResultRefs;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_core::build_progress::main::unreconciled_retention_warning::unreconciled_retention_warning;
use sqlbuild_core::build_progress::main::unrecorded_fingerprints_warning::unrecorded_fingerprints_warning;
use sqlbuild_core::build_progress::models::BuildResultText;
use sqlbuild_host::models::{BuildExecutionResult, BuildStatus};

/// Build result text.
pub fn build_result_text(
    py: Python<'_>,
    native: &BuildExecutionResult<Bound<'_, PyAny>>,
) -> PyResult<BuildResultText> {
    BuildResultRefs {
        failed: native.status == BuildStatus::Failed,
        warning_count: native.warning_count,
        unrecorded_fingerprints: unrecorded_fingerprints_warning(
            native.unrecorded_fingerprint_count,
            native.unrecorded_fingerprint_error.as_deref(),
        )
        .map(|(_, message)| message),
        unreconciled_retention: unreconciled_retention_warning(
            native.unreconciled_retention_error.as_deref(),
        )
        .map(|(_, message)| message),
        models: native.model_results.iter().collect(),
        seeds: native.seed_results.iter().collect(),
        functions: native.function_results.iter().collect(),
        loads: native.load_results.iter().collect(),
        tests: native.test_results.iter().collect(),
        source_audits: native.source_audit_results.iter().collect(),
        end_audits: native.end_audit_results.iter().collect(),
    }
    .text(py)
}
