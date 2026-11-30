//! A worker request retried while the control server is unreachable, failing or busy, for at most the worker's grace period.

use std::time::{Duration, Instant};

use crate::api::errors::ClientError;
use crate::worker::constants::{CONTROL_GRACE_VARIABLE, OUTAGE_FIRST_WAIT, OUTAGE_LONGEST_WAIT};
use crate::worker::models::Unsent;

/// Call `attempt` until it succeeds, the server refuses it, or the server has failed every attempt for `grace`, timed from the first failed attempt's start; waits double between attempts.
pub(crate) fn retry_through_outage<T>(
    grace: Duration,
    mut attempt: impl FnMut() -> Result<T, ClientError>,
) -> Result<T, Unsent> {
    let mut outage: Option<Instant> = None;
    let mut wait: Duration = OUTAGE_FIRST_WAIT;
    loop {
        let started = Instant::now();
        match attempt() {
            Ok(value) => return Ok(value),
            Err(error) if error.retryable() => {
                let since: Instant = *outage.get_or_insert(started);
                let Some(left) = grace.checked_sub(since.elapsed()).filter(|left| !left.is_zero())
                else {
                    return Err(Unsent::Outage { grace, error });
                };
                std::thread::sleep(wait.min(left));
                wait = (wait * 2).min(OUTAGE_LONGEST_WAIT);
            }
            Err(error) => return Err(Unsent::Refused(error)),
        }
    }
}

impl std::fmt::Display for Unsent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(error) => write!(formatter, "the control server refused it: {error}"),
            Self::Outage { grace, error } => write!(
                formatter,
                "the control server was unreachable for {}, the worker's grace period ({CONTROL_GRACE_VARIABLE}); the last attempt failed with: {error}",
                spoken(*grace)
            ),
        }
    }
}

/// `5m`, `90s` or `1h`: the largest whole unit.
fn spoken(duration: Duration) -> String {
    let seconds: u64 = duration.as_secs();
    match seconds {
        0 => format!("{}ms", duration.as_millis()),
        seconds if seconds % 3_600 == 0 => format!("{}h", seconds / 3_600),
        seconds if seconds % 60 == 0 => format!("{}m", seconds / 60),
        seconds => format!("{seconds}s"),
    }
}
