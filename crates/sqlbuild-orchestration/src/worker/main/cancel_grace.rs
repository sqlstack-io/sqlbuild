//! How long a stopping worker's Python steps may take to stop: the supervisor's kill deadline, the server's cap on it, and the grace left after losing the server.

use std::time::Duration;

use sqlbuild_cursor::algebra::main::parse_duration::parse_duration;

use crate::store::errors::ControlError;
use crate::worker::constants::{MAX_CONTROL_GRACE, MIN_LOST_CONTROL_GRACE, STOP_WAIT};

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

/// Whether a worker sent SIGTERM `elapsed` ago is killed now: after `STOP_WAIT`, once no step it reported stopping has grace left (`stopping_left`), and at `cap` whatever they reported.
#[must_use]
pub fn kill_due(elapsed: Duration, stopping_left: Duration, cap: Duration) -> bool {
    elapsed >= STOP_WAIT && (stopping_left.is_zero() || elapsed >= cap)
}

/// The most grace a worker that lost its server `silent_for` after its last heartbeat gives its Python steps, so they stop before the server's silence limit releases the run's claims; never under `MIN_LOST_CONTROL_GRACE`.
#[must_use]
pub fn lost_control_grace(silent_for: Duration) -> Duration {
    MAX_CONTROL_GRACE
        .saturating_sub(silent_for)
        .max(MIN_LOST_CONTROL_GRACE)
}
