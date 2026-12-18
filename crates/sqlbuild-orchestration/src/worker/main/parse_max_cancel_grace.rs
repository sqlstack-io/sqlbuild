//! `[server] max_cancel_grace`: the longest a supervisor waits for a stopping worker's Python steps.

use std::time::Duration;

use sqlbuild_cursor::algebra::main::parse_duration::parse_duration;

use crate::store::errors::ControlError;
use crate::worker::constants::STOP_WAIT;

/// `[server] max_cancel_grace` as a duration such as `10m`, at least `STOP_WAIT`.
pub fn parse_max_cancel_grace(text: &str) -> Result<Duration, ControlError> {
    parse_duration(text.trim())
        .and_then(|digits| digits.fixed_seconds())
        .map(|seconds| Duration::from_secs(seconds.unsigned_abs()))
        .filter(|cap| *cap >= STOP_WAIT)
        .ok_or_else(|| {
            ControlError::Invalid(format!(
                "max_cancel_grace must be a duration of at least 1m, such as \"10m\", not {text:?}"
            ))
        })
}
