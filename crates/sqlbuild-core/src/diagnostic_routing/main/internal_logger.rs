//! `internal_logger`: whether a record uses internal diagnostic routes.

use crate::diagnostic_routing::constants::{LOGGER_PREFIX, LOGGER_ROOT_NAME, RECOVERY_LOGGER};

/// Whether `name` belongs to SQLBuild or its connection recovery worker.
#[must_use]
pub fn internal_logger(name: &str) -> bool {
    name == LOGGER_ROOT_NAME || name.starts_with(LOGGER_PREFIX) || name == RECOVERY_LOGGER
}
