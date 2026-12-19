//! Shared fence validation using a fresh database-clock reading in the writer transaction.

use chrono::{DateTime, TimeDelta, Utc};

use crate::scheduler::constants::NEAR_LEASE_END_SECONDS;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::types::StoredLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, LeaseStep};
use dagnet_store::store::types::Row;

/// Fail with a fence naming `step` unless `lease` still holds, logging how late its renewal came; log a step that runs close to the stored lease's end, which a renewal since `lease` was read may have moved.
pub async fn check_lease(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    step: LeaseStep,
) -> Result<ControlTransaction, ControlError> {
    crate::scheduler::main::entering::entering(step.name, Some(lease));
    if let Some(writer) = transaction.writer() {
        writer.step.get_or_init(|| step);
    }
    let host = transaction.store.host();
    let clock = if transaction.is_postgres() {
        "clock_timestamp()"
    } else {
        "strftime('%Y-%m-%dT%H:%M:%f000Z','now')"
    };
    let (mut transaction, rows) = query(transaction,
        &format!("SELECT {clock} AS now, holder, epoch, expires_at FROM (SELECT 1) AS anchor LEFT JOIN {{prefix}}scheduler_lease ON name='scheduler'"), vec![]).await?;
    let row = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("database clock did not return a timestamp".into()))?;
    let now: DateTime<Utc> = serde_json::from_value(row["now"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    #[cfg(feature = "test-support")]
    let now = dagnet_store::store::testing::database_clock().unwrap_or(now);
    transaction.now = now;
    let stored = stored_lease(row);
    let Ok(Some((holder, epoch, expires_at))) = stored else {
        return Err(lease.fenced(host, step, (stored, now)));
    };
    if holder != lease.holder || epoch != lease.epoch || expires_at <= now {
        return Err(lease.fenced(host, step, (stored, now)));
    }
    let remaining: TimeDelta = expires_at - now;
    if remaining < TimeDelta::seconds(NEAR_LEASE_END_SECONDS) {
        (host.log_line)(&format!(
            "scheduler_step_near_lease_end step=\"{}\" run_id={} remaining_ms={}",
            step.name,
            step.run_id
                .map_or_else(|| "-".to_owned(), |run_id| run_id.to_string()),
            remaining.num_milliseconds()
        ));
    }
    Ok(transaction)
}

/// A missing lease still returns the database time for fencing diagnostics.
fn stored_lease(row: &Row) -> Result<Option<StoredLease>, ControlError> {
    if row["holder"].is_null() {
        return Ok(None);
    }
    let field = |name: &str| row.get(name).cloned().unwrap_or_default();
    let decoded = (
        serde_json::from_value(field("holder")),
        serde_json::from_value(field("epoch")),
        serde_json::from_value(field("expires_at")),
    );
    match decoded {
        (Ok(holder), Ok(epoch), Ok(expires_at)) => Ok(Some((holder, epoch, expires_at))),
        _ => Err(ControlError::Invalid(
            "the scheduler lease row did not decode".into(),
        )),
    }
}
