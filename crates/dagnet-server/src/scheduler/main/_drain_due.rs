//! Drain a bounded page of due schedules or sensors, renewing the lease between persisted evaluations; a trigger whose job or snapshot can't be read, or a sensor whose check fails, is skipped on its own.
use crate::scheduler::types::SchedulerHost;

use crate::scheduler::models::DueKind;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Evaluate up to 100 due triggers of `kind`, oldest due first; how many were evaluated and the ticks they took.
pub(crate) async fn drain_due<H: SchedulerHost>(
    store: &ControlStore,
    (mut lease, origin): (SchedulerLease, Option<&str>),
    kind: DueKind,
) -> Result<(SchedulerLease, usize, usize), ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT s.trigger_id FROM {prefix}trigger_state s JOIN {prefix}triggers t ON t.trigger_id=s.trigger_id \
         JOIN {prefix}locations l ON l.location_id=t.location_id \
         WHERE t.kind=$2 AND s.status='running' AND s.next_due_at<=$1 AND t.removed_in_snapshot_id IS NULL AND l.archived_at IS NULL \
         ORDER BY s.next_due_at, s.trigger_id LIMIT 100",
        vec![Parameter::Time(now), Parameter::Text(kind.stored().into())]).await?;
    commit(transaction).await?;
    let (mut evaluated, mut ticks) = (0, 0);
    for row in rows {
        let trigger_id: uuid::Uuid = serde_json::from_value(row["trigger_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let result = match kind {
            DueKind::Schedule => H::evaluate_schedule(store, &lease, trigger_id)
                .await
                .map(ticks_taken),
            DueKind::Sensor => H::sensor(store, &lease, (trigger_id, origin)).await,
        };
        match result {
            Ok(Some(taken)) => {
                evaluated += 1;
                ticks += taken;
            }
            Ok(None) => {}
            Err(ControlError::UnreadableSnapshot { .. }) => {
                H::skip(store, &lease, trigger_id, None).await?;
            }
            Err(error) if kind == DueKind::Sensor && !error.ends_cycle() => {
                H::skip(store, &lease, trigger_id, Some(&error)).await?;
            }
            Err(error) => return Err(error),
        }
        lease = renew_lease(store, &lease).await?;
    }
    Ok((lease, evaluated, ticks))
}

fn ticks_taken(plan: Option<dagnet_control::scheduler::models::TickPlan>) -> Option<usize> {
    plan.map(|plan| plan.actions.len())
}
