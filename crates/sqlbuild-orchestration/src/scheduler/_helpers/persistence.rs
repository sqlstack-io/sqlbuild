//! Deterministic tick insertion gates all run facts; retries cannot queue a second run.

use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{RunCommand, RunKind, RunOrigin, RunRequest};
use crate::scheduler::models::{DueTrigger, SchedulerLease, TickDecision, TickPlan};
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{Change, ControlTransaction, Parameter};

pub(crate) async fn persist_ticks(
    transaction: ControlTransaction,
    (trigger, lease): (&DueTrigger, &SchedulerLease),
    plan: &TickPlan,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let (mut transaction, write_set) = job_write_set(
        transaction,
        trigger.snapshot_id,
        (&trigger.job_json.selection, &trigger.job_json.settings),
    )
    .await?;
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
            "INSERT INTO sqb_ticks (tick_id, trigger_id, scheduled_for, evaluated_at, epoch, outcome, run_id, covered_by_run_id, active_run_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (trigger_id, scheduled_for) DO NOTHING RETURNING tick_id",
            vec![Parameter::Id(action.tick_id), Parameter::Id(trigger.trigger_id), Parameter::Time(action.scheduled_for), Parameter::Time(now), Parameter::Integer(lease.epoch),
                Parameter::Text(outcome.into()), Parameter::OptionalId(run), Parameter::OptionalId(covered), Parameter::OptionalId(active)]).await?;
        if !inserted.is_empty() {
            transaction
                .changes
                .insert(Change::Trigger(trigger.trigger_id));
        }
        if let Some(run_id) = run
            && !inserted.is_empty()
        {
            let request = RunRequest {
                run_id,
                location_id: trigger.location_id,
                target: trigger.target.clone(),
                snapshot_id: trigger.snapshot_id,
                image_id: trigger.image_id.clone(),
                kind: trigger.run_kind,
                command: RunCommand::Build,
                origin: RunOrigin::Schedule,
                job_key: Some(trigger.job_key.clone()),
                parent_run_id: None,
                root_run_id: run_id,
                trigger_id: Some(trigger.trigger_id),
                tick_id: Some(action.tick_id),
                rerun_of_run_id: None,
                requested_by: "system:scheduler".into(),
                priority: 0,
                selection: trigger.job_json.selection.clone(),
                write_set: if trigger.run_kind == RunKind::Group {
                    Default::default()
                } else {
                    write_set.clone()
                },
                settings: trigger.job_json.settings.clone(),
                window: None,
                pools: trigger.job_json.pools.clone(),
                narrowing: None,
                jobs: Default::default(),
                job_settings: Default::default(),
                retry: None,
                member_attempt: None,
                chain_run_id: None,
                stale_reads: Vec::new(),
            };
            transaction = queue_run(transaction, &request).await?;
        }
    }
    let changed;
    (transaction, changed) = query(transaction,
        "UPDATE sqb_trigger_state SET last_tick_for=$1, next_due_at=$2 WHERE trigger_id=$3 \
         AND (last_tick_for IS DISTINCT FROM $1 OR next_due_at IS DISTINCT FROM $2) RETURNING trigger_id",
        vec![Parameter::OptionalTime(plan.last_tick_for), Parameter::OptionalTime(plan.next_due_at), Parameter::Id(trigger.trigger_id)]).await?;
    if !changed.is_empty() {
        transaction
            .changes
            .insert(Change::Trigger(trigger.trigger_id));
    }
    Ok(transaction)
}
