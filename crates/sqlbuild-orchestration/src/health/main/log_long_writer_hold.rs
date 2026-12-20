//! Log a control-store writer hold over budget, as SQLBuild's stores do.

use std::time::Duration;

use crate::health::_helpers::writer_summary;
use dagnet_store::store::models::WriterHolder;

/// Log that `writer` held the writer lock for `held` and ran `statements` statements, over the writer budget.
pub(crate) fn log_long_writer_hold(writer: &WriterHolder, held: Duration, statements: u64) {
    writer_summary::log_long_writer_hold(writer, held, statements);
}
