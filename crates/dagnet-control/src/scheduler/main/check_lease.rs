//! Shared fence validation using a fresh database-clock reading in the writer transaction.

use chrono::{DateTime, TimeDelta, Utc};

use crate::scheduler::constants::NEAR_LEASE_END_SECONDS;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::types::StoredLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::refresh_clock::refresh_clock;
use dagnet_store::store::models::{ControlTransaction, LeaseStep, Parameter};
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
    let transaction = refresh_clock(transaction).await?;
    let now = transaction.now;
    let host = transaction.store.host();
    let (transaction, rows) = query(transaction,
        "SELECT epoch, expires_at FROM {prefix}scheduler_lease WHERE name='scheduler' AND holder=$1 AND epoch=$2 AND expires_at>$3",
        vec![Parameter::Id(lease.holder), Parameter::Integer(lease.epoch), Parameter::Time(now)]).await?;
    let Some(row) = rows.first() else {
        let stored = query(
            transaction,
            "SELECT holder, epoch, expires_at FROM {prefix}scheduler_lease WHERE name='scheduler'",
            vec![],
        )
        .await
        .and_then(|(_, rows)| stored_lease(&rows));
        return Err(lease.fenced(host, step, (stored, now)));
    };
    let expires_at: DateTime<Utc> = serde_json::from_value(row["expires_at"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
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

/// The holder, epoch and end of the stored lease in `rows`, read by `SELECT holder, epoch, expires_at`.
fn stored_lease(rows: &[Row]) -> Result<Option<StoredLease>, ControlError> {
    let Some(row) = rows.first() else {
        return Ok(None);
    };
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
