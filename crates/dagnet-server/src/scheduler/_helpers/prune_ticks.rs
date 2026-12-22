//! Tick expiry is fenced, batched cleanup that keeps each trigger's cursor tick and run links.
use crate::scheduler::models::SchedulerState;
use crate::scheduler::types::SchedulerHost;

use std::time::{Duration, Instant};

use chrono::TimeDelta;
use uuid::Uuid;

use crate::scheduler::constants::{
    TICK_RETENTION_BATCH, TICK_RETENTION_BATCHES_PER_PASS, TICK_RETENTION_DAYS,
    TICK_RETENTION_INTERVAL_SECONDS,
};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, LeaseStep, Parameter, TransactionMode};

/// Run the leader's tick cleanup at most once per interval; a capped pass runs again next cycle.
pub(crate) async fn prune_ticks_when_due<H: SchedulerHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    pruned_at: Option<Instant>,
) -> Result<Option<Instant>, ControlError> {
    let interval = Duration::from_secs(TICK_RETENTION_INTERVAL_SECONDS);
    match pruned_at {
        Some(at) if at.elapsed() < interval => Ok(Some(at)),
        _ => {
            let deleted = SchedulerState::prune_ticks::<H>(store, lease).await?;
            Ok(
                if deleted == TICK_RETENTION_BATCH * TICK_RETENTION_BATCHES_PER_PASS {
                    pruned_at
                } else {
                    Some(Instant::now())
                },
            )
        }
    }
}

impl SchedulerState {
    /// One bounded pass over covered and skipped ticks; requested ticks stay, as does any tick a run points at.
    pub async fn prune_ticks<H: SchedulerHost>(
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<usize, ControlError> {
        let mut deleted = 0;
        for _ in 0..TICK_RETENTION_BATCHES_PER_PASS {
            let mut transaction = check_lease(
                begin(store, TransactionMode::Write).await?,
                lease,
                LeaseStep {
                    name: "deleting old ticks",
                    run_id: None,
                },
            )
            .await?;
            let cutoff = transaction.now - TimeDelta::days(TICK_RETENTION_DAYS);
            let rows;
            (transaction, rows) = query(
            transaction,
            "DELETE FROM {prefix}ticks WHERE tick_id IN (SELECT k.tick_id FROM {prefix}ticks k \
             WHERE k.outcome IN ('covered','skipped') AND k.scheduled_for<$1 \
             AND k.scheduled_for<(SELECT MAX(l.scheduled_for) FROM {prefix}ticks l WHERE l.trigger_id=k.trigger_id) \
             AND NOT EXISTS (SELECT 1 FROM {prefix}runs r WHERE r.tick_id=k.tick_id) \
             ORDER BY k.scheduled_for, k.tick_id LIMIT $2) RETURNING trigger_id",
            vec![
                Parameter::Time(cutoff),
                Parameter::Integer(TICK_RETENTION_BATCH as i64),
            ],
        )
        .await?;
            for row in &rows {
                let trigger_id: Uuid = serde_json::from_value(row["trigger_id"].clone())
                    .map_err(|error| ControlError::Invalid(error.to_string()))?;
                transaction.changes.insert(H::trigger_change(trigger_id));
            }
            commit(
                check_lease(
                    transaction,
                    lease,
                    LeaseStep {
                        name: "deleting old ticks",
                        run_id: None,
                    },
                )
                .await?,
            )
            .await?;
            deleted += rows.len();
            if rows.len() < TICK_RETENTION_BATCH {
                break;
            }
        }
        Ok(deleted)
    }
}
