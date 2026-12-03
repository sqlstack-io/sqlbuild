//! A writer that held the lock longer than a location's progress ping interval records when it let go, so every server process can tell late pings from silence.

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{ControlTransaction, Parameter, TransactionMode};

/// Record when this transaction's long hold ends, on the database clock, in the row every process reads, just before it commits; a migration, which may run before the row's table exists, records none.
pub(crate) async fn record_long_hold(
    transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    let Some(taken) = transaction.writer_taken else {
        return Ok(transaction);
    };
    let held = taken.elapsed();
    if transaction.mode == TransactionMode::Migrate || held <= WORK_PROGRESS_INTERVAL {
        return Ok(transaction);
    }
    let transaction = refresh_clock(transaction).await?;
    let ended_at = transaction.now;
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_writer_holds (singleton, ended_at) VALUES (1, $1) \
         ON CONFLICT (singleton) DO UPDATE SET ended_at=excluded.ended_at",
        vec![Parameter::Time(ended_at)],
    )
    .await?;
    Ok(transaction)
}
