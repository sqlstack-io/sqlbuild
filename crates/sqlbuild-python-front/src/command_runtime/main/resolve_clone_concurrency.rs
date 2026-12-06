//! How many relations a clone on `selected_target` copies at once.

use crate::command_runtime::_helpers::concurrency::{CONCURRENCY, concurrency_layers};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::effective::main::effective_clone_concurrency::effective_clone_concurrency;
use sqlbuild_config::effective::models::EffectiveConcurrency;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The clone's limit: `--concurrency`, the target's, `[settings]` when either config file sets it, else the clone default.
pub fn resolve_clone_concurrency(
    requested: &Bound<'_, PyAny>,
    discovered: &Bound<'_, PyAny>,
    selected_target: &Bound<'_, PyAny>,
) -> PyResult<EffectiveConcurrency> {
    let project_config: Bound<'_, PyAny> = native_field(discovered, "project_config")?;
    let local_config: Bound<'_, PyAny> = native_field(discovered, "local_config")?;
    let settings_set: bool = native_field(&project_config, "setting_keys")?
        .contains(CONCURRENCY)?
        || native_field(&local_config, "setting_overrides")?.contains(CONCURRENCY)?;
    Ok(effective_clone_concurrency(
        &concurrency_layers(requested, (&project_config, &local_config), selected_target)?,
        settings_set,
    ))
}
