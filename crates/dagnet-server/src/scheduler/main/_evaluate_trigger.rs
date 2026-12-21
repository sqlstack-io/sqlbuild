//! Fence, decide and publish using one serialized transaction and its database clock.

use uuid::Uuid;

use crate::scheduler::_helpers::persistence::persist_ticks;
use crate::scheduler::main::active_job_run::active_job_run;
use crate::scheduler::models::TriggerStatus;
use crate::scheduler::types::SchedulerHost;

use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::main::plan_ticks::plan_ticks;
use dagnet_control::scheduler::models::{SchedulerLease, TickPlan, TickState};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, LeaseStep, Parameter, TransactionMode};

/// A removed or paused trigger is inert; a lost fence rolls back every write, including Recall.
pub(crate) async fn evaluate_trigger<H: SchedulerHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    trigger_id: Uuid,
) -> Result<Option<TickPlan>, ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "evaluating a trigger",
            run_id: None,
        },
    )
    .await?;
    let (transaction, rows) = query(transaction,
        "SELECT t.trigger_id, t.location_id, t.target, t.job_key, t.snapshot_id, s.image_id, t.definition_json, j.definition_json AS job_json, j.kind AS run_kind, \
         state.started_at, state.last_tick_for, state.status FROM {prefix}triggers t \
         JOIN {prefix}trigger_state state ON state.trigger_id=t.trigger_id JOIN {prefix}snapshots s ON s.snapshot_id=t.snapshot_id \
         JOIN {prefix}jobs j ON j.location_id=t.location_id AND j.target=t.target AND j.job_key=t.job_key \
         WHERE t.trigger_id=$1 AND t.kind='schedule' AND t.removed_in_snapshot_id IS NULL",
        vec![Parameter::Id(trigger_id)]).await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    let trigger = H::decode(row)?;
    if trigger.status != TriggerStatus::Running {
        return Ok(None);
    }
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT r.run_id, r.request_json FROM {prefix}runs r WHERE r.location_id=$1 AND r.target=$2 AND r.job_key=$3 \
         AND r.status='queued' AND r.cancel_requested_at IS NULL \
         AND r.worker_instance IS NULL AND r.request_json->>'retry' IS NULL ORDER BY r.queued_at, r.run_id",
        vec![
            Parameter::Id(trigger.location_id),
            Parameter::Text(trigger.target.clone()),
            Parameter::Text(trigger.job_key.clone()),
        ],
    )
    .await?;
    let covering: Vec<_> = rows
        .into_iter()
        .filter(|row| H::covers(&row["request_json"]))
        .take(1)
        .collect();
    let waiting_run = first_run(&covering)?;
    let (transaction, active_run) = if H::queues(&trigger) {
        (transaction, None)
    } else {
        active_job_run(
            transaction,
            (trigger.location_id, &trigger.target, &trigger.job_key),
        )
        .await?
    };
    let plan = plan_ticks(
        H::schedule(&trigger),
        &TickState {
            trigger_id,
            started_at: trigger.started_at,
            last_tick_for: trigger.last_tick_for,
            waiting_run,
            active_run,
        },
        now,
    )?;
    let transaction = persist_ticks::<H>(transaction, (&trigger, lease), &plan).await?;
    let transaction = check_lease(
        transaction,
        lease,
        LeaseStep {
            name: "evaluating a trigger",
            run_id: None,
        },
    )
    .await?;
    commit(transaction).await?;
    Ok(Some(plan))
}

fn first_run(rows: &[dagnet_store::store::types::Row]) -> Result<Option<Uuid>, ControlError> {
    rows.first()
        .and_then(|row| row.get("run_id"))
        .and_then(serde_json::Value::as_str)
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))
}
