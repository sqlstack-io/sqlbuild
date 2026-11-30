//! How a worker says why it gave up a request.

use std::time::Duration;

use crate::worker::constants::CONTROL_GRACE_VARIABLE;
use crate::worker::models::Unsent;

impl std::fmt::Display for Unsent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(error) => write!(formatter, "the control server refused it: {error}"),
            Self::Outage { grace, error } => write!(
                formatter,
                "the control server was unreachable for {}, the worker's grace period ({CONTROL_GRACE_VARIABLE}); the last attempt failed with: {error}",
                spoken(grace)
            ),
        }
    }
}

/// `5m`, `90s` or `1h`: the largest whole unit.
pub(crate) fn spoken(duration: &Duration) -> String {
    let seconds: u64 = duration.as_secs();
    match seconds {
        0 => format!("{}ms", duration.as_millis()),
        seconds if seconds % 3_600 == 0 => format!("{}h", seconds / 3_600),
        seconds if seconds % 60 == 0 => format!("{}m", seconds / 60),
        seconds => format!("{seconds}s"),
    }
}
