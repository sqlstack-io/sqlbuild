//! How `sqb location serve` resolves its warehouse sync settings and plan slots from a flag, the environment and `[control]`.

use sqlbuild_config::project::constants::MAX_PLAN_SLOTS;
use sqlbuild_config::project::main::sync_interval_seconds::sync_interval_seconds;
use sqlbuild_config::project::main::sync_retry_seconds::sync_retry_seconds;
use sqlbuild_config::project::models::ControlConfig;
use sqlbuild_orchestration::store::errors::ControlError;

use crate::native_commands::constants::{
    DEFAULT_PLAN_SLOTS, PLAN_SLOTS_ENV, SAFETY_SYNC_ENV, SYNC_RETRY_ENV,
};

/// The safety sync interval from the flag, then the environment, then the project; `None` when unset.
pub(crate) fn safety_sync_setting(
    flag: Option<&str>,
    environment: Option<&str>,
    project: impl FnOnce() -> Result<ControlConfig, String>,
) -> Result<Option<u64>, String> {
    if let Some(text) = flag {
        return sync_interval_seconds(text)
            .map(Some)
            .map_err(|help| format!("--sync-at-least-every {help}"));
    }
    control_setting(
        (SAFETY_SYNC_ENV, environment),
        sync_interval_seconds,
        || Ok(project()?.sync_at_least_every_seconds),
    )
}

/// The wait after a failed warehouse read from the environment, then the project; `None` when unset.
pub(crate) fn sync_retry_setting(
    environment: Option<&str>,
    project: impl FnOnce() -> Result<ControlConfig, String>,
) -> Result<Option<u64>, String> {
    control_setting((SYNC_RETRY_ENV, environment), sync_retry_seconds, || {
        Ok(project()?.sync_retry_after_seconds)
    })
}

/// How many plans the location runs at once, from the environment, then the project, then the default.
pub(crate) fn plan_slots_setting(
    environment: Option<&str>,
    project: impl FnOnce() -> Result<ControlConfig, String>,
) -> Result<u32, String> {
    let slots = control_setting((PLAN_SLOTS_ENV, environment), plan_slot_count, || {
        Ok(project()?.plan_slots.map(u64::from))
    })?;
    Ok(slots.map_or(DEFAULT_PLAN_SLOTS, |slots| {
        u32::try_from(slots).unwrap_or(DEFAULT_PLAN_SLOTS)
    }))
}

/// A plan slot count of 1 to `MAX_PLAN_SLOTS`.
fn plan_slot_count(text: &str) -> Result<u64, &'static str> {
    match text.trim().parse::<u64>() {
        Ok(slots) if (1..=MAX_PLAN_SLOTS.unsigned_abs()).contains(&slots) => Ok(slots),
        _ => Err("must be a whole number from 1 to 32"),
    }
}

/// An environment variable's text, `None` when unset; a value that isn't text is an error.
pub(crate) fn environment_text(name: &str) -> Result<Option<String>, ControlError> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(ControlError::Invalid(format!("{name} must be text")))
        }
    }
}

/// A non-blank environment value parsed, its error naming the variable; otherwise the project's value.
fn control_setting(
    (name, environment): (&str, Option<&str>),
    parse: fn(&str) -> Result<u64, &'static str>,
    project: impl FnOnce() -> Result<Option<u64>, String>,
) -> Result<Option<u64>, String> {
    match environment.filter(|text| !text.trim().is_empty()) {
        Some(text) => parse(text)
            .map(Some)
            .map_err(|help| format!("{name} {help}")),
        None => project(),
    }
}
