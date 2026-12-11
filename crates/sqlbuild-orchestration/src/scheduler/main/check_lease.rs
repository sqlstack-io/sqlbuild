//! Shared fence validation using a fresh database-clock reading in the writer transaction.

use chrono::TimeDelta;

use crate::scheduler::constants::NEAR_LEASE_END_SECONDS;
use crate::scheduler::models::SchedulerLease;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{ControlTransaction, LeaseStep, Parameter};

/// Fail with a fence naming `step` unless `lease` still holds; log a step that runs close to the lease's end.
pub(crate) async fn check_lease(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    step: LeaseStep,
) -> Result<ControlTransaction, ControlError> {
    let transaction = refresh_clock(transaction).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT epoch FROM sqb_scheduler_lease WHERE name='scheduler' AND holder=$1 AND epoch=$2 AND expires_at>$3",
        vec![Parameter::Id(lease.holder), Parameter::Integer(lease.epoch), Parameter::Time(now)]).await?;
    if rows.is_empty() {
        return Err(ControlError::Fenced(Some(step)));
    }
    let remaining: TimeDelta = lease.expires_at - now;
    if remaining < TimeDelta::seconds(NEAR_LEASE_END_SECONDS) {
        eprintln!(
            "scheduler_step_near_lease_end step=\"{}\" run_id={} remaining_ms={}",
            step.name,
            step.run_id
                .map_or_else(|| "-".to_owned(), |run_id| run_id.to_string()),
            remaining.num_milliseconds()
        );
    }
    Ok(transaction)
}
