//! In a delta, the whole project's rules request with the rerun rows taken from `request`.

use crate::compile_delta::_helpers::rules_rows::replaced_models;
use crate::compile_delta::_helpers::rules_rows::replaced_tests;
use crate::compile_delta::_helpers::rules_rows::restored;
use pyo3::PyResult;
use sqlbuild_core::full_compile::constants::BUILT_IN_RULES_NOT_RUN;
use sqlbuild_core::full_compile::constants::CROSS_MODEL_RULE;
use sqlbuild_core::full_compile::constants::RULES_REQUEST_FINDINGS;
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::compile_context::models::BaseRules;
use sqlbuild_python_base::compile_context::models::PendingRules;
use sqlbuild_rules::engine::main::needs_json_grains::needs_json_grains;
use sqlbuild_rules::models::EvaluateRequest;

/// In a delta, the whole project's rules request with the rerun rows taken from `request`.
pub fn whole_project_request(request: EvaluateRequest) -> PyResult<EvaluateRequest> {
    let Some(injection) = injection() else {
        return Ok(request);
    };
    if needs_json_grains(&request).unwrap_or(true) {
        return Err(delta_unsupported(CROSS_MODEL_RULE));
    }
    let taken: Option<BaseRules> = injection
        .rules
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .and_then(PendingRules::resolved);
    let Some(base) = taken else {
        return Err(delta_unsupported(BUILT_IN_RULES_NOT_RUN));
    };
    if !request.initial_findings.is_empty() || !base.request.initial_findings.is_empty() {
        return Err(delta_unsupported(RULES_REQUEST_FINDINGS));
    }
    let mut whole: EvaluateRequest = restored(base);
    whole.models = replaced_models(whole.models, request.models, &injection.model_names)?;
    whole.sql_tests = replaced_tests(&whole.sql_tests, request.sql_tests)?;
    Ok(whole)
}
