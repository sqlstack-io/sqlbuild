//! Write a writer that held the control database's writer lock past a location's progress ping interval to the server log, by the operation that held it.

use std::time::Duration;

/// One `key=value` log line for a writer hold of `held` by `operation`: an API route template, or `background work`.
pub(crate) fn log_long_writer_hold(operation: &str, held: Duration) {
    eprintln!(
        "long_writer_hold operation={operation} held_ms={}",
        held.as_millis()
    );
}
