//! Deterministic tick insertion gates all run facts; retries cannot queue a second run.

use crate::scheduler::types::{PublishedSchedule, SchedulerHost};
use dagnet_control::scheduler::models::{SchedulerLease, TickDecision, TickPlan};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, NullKind, Parameter};

pub(crate) async fn persist_ticks<H: SchedulerHost>(
    transaction: ControlTransaction,
    (trigger, lease): (&PublishedSchedule<H>, &SchedulerLease),
    plan: &TickPlan,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let (mut transaction, inputs) = H::freeze(transaction, trigger).await?;
    for action in &plan.actions {
        let (outcome, run, covered, active) = match action.decision {
            TickDecision::Requested { run_id } => ("requested", Some(run_id), None, None),
            TickDecision::Covered { covered_by_run_id } => {
                ("covered", None, Some(covered_by_run_id), None)
            }
            TickDecision::Skipped { active_run_id } => ("skipped", None, None, Some(active_run_id)),
        };
        let inserted;
        (transaction, inserted) = query(transaction,
            "INSERT INTO {prefix}ticks (tick_id, trigger_id, scheduled_for, evaluated_at, epoch, outcome, run_id, covered_by_run_id, active_run_id, \
             missed_count, first_missed_at, last_missed_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT (trigger_id, scheduled_for) DO NOTHING RETURNING tick_id",
            vec![Parameter::Id(action.tick_id), Parameter::Id(trigger.trigger_id), Parameter::Time(action.scheduled_for), Parameter::Time(now), Parameter::Integer(lease.epoch),
                Parameter::Text(outcome.into()), Parameter::OptionalId(run), Parameter::OptionalId(covered), Parameter::OptionalId(active),
                action.missed.map_or(Parameter::Null(NullKind::Integer), |missed| Parameter::Integer(missed.count)),
                Parameter::OptionalTime(action.missed.map(|missed| missed.first)),
                Parameter::OptionalTime(action.missed.map(|missed| missed.last))]).await?;
        if !inserted.is_empty() {
            transaction
                .changes
                .insert(H::trigger_change(trigger.trigger_id));
        }
        if let Some(run_id) = run
            && !inserted.is_empty()
        {
            transaction =
                H::queue(transaction, (trigger, &inputs), (run_id, action.tick_id)).await?;
        }
    }
    let changed;
    (transaction, changed) = query(transaction,
        "UPDATE {prefix}trigger_state SET last_tick_for=$1, next_due_at=$2 WHERE trigger_id=$3 \
         AND (last_tick_for IS DISTINCT FROM $1 OR next_due_at IS DISTINCT FROM $2) RETURNING trigger_id",
        vec![Parameter::OptionalTime(plan.last_tick_for), Parameter::OptionalTime(plan.next_due_at), Parameter::Id(trigger.trigger_id)]).await?;
    if !changed.is_empty() {
        transaction
            .changes
            .insert(H::trigger_change(trigger.trigger_id));
    }
    Ok(transaction)
}
