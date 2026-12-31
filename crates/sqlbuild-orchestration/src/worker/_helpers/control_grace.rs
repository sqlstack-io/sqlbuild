//! How long this worker keeps going while its control server is unreachable.

use std::time::Duration;

use dagnet_cursor::algebra::main::parse_duration::parse_duration;

use crate::worker::constants::{CONTROL_GRACE_VARIABLE, DEFAULT_CONTROL_GRACE};
use crate::worker::errors::WorkerError;
use dagnet_server::run_process::constants::MAX_CONTROL_GRACE;

/// `CONTROL_GRACE_VARIABLE` as a duration such as `5m`, at most `MAX_CONTROL_GRACE`, or five minutes when it is unset.
pub(crate) fn control_grace() -> Result<Duration, WorkerError> {
    let Some(text) = std::env::var_os(CONTROL_GRACE_VARIABLE) else {
        return Ok(DEFAULT_CONTROL_GRACE);
    };
    let value: String = text.to_string_lossy().into_owned();
    parse_duration(value.trim())
        .and_then(|digits| digits.fixed_seconds())
        .map(|seconds| Duration::from_secs(seconds.unsigned_abs()))
        .filter(|grace| !grace.is_zero() && *grace <= MAX_CONTROL_GRACE)
        .ok_or(WorkerError::ControlGrace { value })
}
