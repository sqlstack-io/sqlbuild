//! Log a control-store writer hold over budget.

use std::time::Duration;

use crate::store::constants::{WRITER_HOLD_BUDGET, WRITER_STATEMENT_BUDGET};
use crate::store::models::WriterHolder;

/// One warning per turn, even when the writer exceeded both limits.
pub fn log_long_writer_hold(writer: &WriterHolder, held: Duration, statements: u64) {
    let id = |value: Option<uuid::Uuid>| value.map_or_else(|| "-".to_owned(), |id| id.to_string());
    eprintln!(
        "long_writer_hold operation=\"{}\" held_ms={} budget_ms={} statements={statements} budget_statements={WRITER_STATEMENT_BUDGET} run_id={} group_id={} user_id={}",
        writer.operation_name(),
        held.as_millis(),
        WRITER_HOLD_BUDGET.as_millis(),
        id(writer.step.get().and_then(|step| step.run_id)),
        id(writer.group.get().copied()),
        id(writer.principal.get().copied())
    );
}
