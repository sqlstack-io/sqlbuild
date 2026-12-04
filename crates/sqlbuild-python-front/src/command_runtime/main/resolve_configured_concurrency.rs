//! `resolve_concurrency` from the project and local configs themselves.

use crate::command_runtime::_helpers::concurrency::concurrency_layers;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::effective::main::effective_concurrency::effective_concurrency;
use sqlbuild_config::effective::models::EffectiveConcurrency;

/// `resolve_concurrency` from the project and local configs themselves.
pub fn resolve_configured_concurrency(
    requested: &Bound<'_, PyAny>,
    configs: (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    selected_target: &Bound<'_, PyAny>,
) -> PyResult<EffectiveConcurrency> {
    Ok(effective_concurrency(&concurrency_layers(
        requested,
        configs,
        selected_target,
    )?))
}
