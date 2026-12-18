//! A worker request retried while the control server is unreachable, failing or busy, for at most the worker's grace period.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::worker::constants::{OUTAGE_FIRST_WAIT, OUTAGE_LONGEST_WAIT};
use crate::worker::models::{Grace, Unsent};
use dagnet_api::api::errors::ClientError;

/// Call `attempt` until it succeeds, the server refuses it, or the worker gives up on its server: `lost` is set, or every attempt has failed for `grace`'s period, timed from the first failed attempt's start. Waits double between attempts.
pub fn retry_through_outage<T>(
    (grace, lost): (Grace, &AtomicBool),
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
                let Some(left) = grace
                    .period
                    .checked_sub(since.elapsed())
                    .filter(|left| !left.is_zero() && !lost.load(Ordering::Acquire))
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
