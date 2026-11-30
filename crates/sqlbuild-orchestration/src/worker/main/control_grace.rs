//! How long this worker keeps going while the control server is unreachable.

use std::time::Duration;

use sqlbuild_cursor::algebra::main::parse_duration::parse_duration;

use crate::worker::constants::{CONTROL_GRACE_VARIABLE, DEFAULT_CONTROL_GRACE};
use crate::worker::errors::WorkerError;

/// `CONTROL_GRACE_VARIABLE` as a duration such as `5m`, or five minutes when it is unset.
pub fn control_grace() -> Result<Duration, WorkerError> {
    let Some(text) = std::env::var_os(CONTROL_GRACE_VARIABLE) else {
        return Ok(DEFAULT_CONTROL_GRACE);
    };
    text.to_str()
        .and_then(|text| parse_duration(text.trim()))
        .and_then(|digits| digits.fixed_seconds())
        .and_then(|seconds| u64::try_from(seconds).ok())
        .filter(|seconds| *seconds > 0)
        .map(Duration::from_secs)
        .ok_or(WorkerError::Configuration(
            "SQLBUILD_WORKER_CONTROL_GRACE must be a duration in days, hours, minutes or seconds, such as \"5m\"",
        ))
}
