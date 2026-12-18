//! Log a long control-store writer hold, as SQLBuild's stores do.

use std::time::Duration;

use crate::health::_helpers::writer_summary;

/// Log that `operation`, an API route template or `background work`, held the writer for `held`.
pub(crate) fn log_long_writer_hold(operation: &str, held: Duration) {
    writer_summary::log_long_writer_hold(operation, held);
}
