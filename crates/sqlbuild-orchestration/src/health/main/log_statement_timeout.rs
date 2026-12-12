//! Write background work the control database stopped at its statement limit to the server log, with when it retries.

use std::time::Duration;

/// One `key=value` line for `work` stopped at the control database's statement limit: when it runs again, and for how long and how many times in a row it has been stopped.
pub(crate) fn log_statement_timeout(
    work: &str,
    retry_in: Duration,
    (stopped_for, times): (Duration, u32),
) {
    eprintln!(
        "statement_timeout_retry work={work} retry_in_ms={} timed_out_for_ms={} times={times}",
        retry_in.as_millis(),
        stopped_for.as_millis()
    );
}
