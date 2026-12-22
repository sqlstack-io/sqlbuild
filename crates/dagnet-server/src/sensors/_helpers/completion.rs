//! Every tick's result uses the same lease, snapshot, cursor and terminal boundary; a delivered event makes the sensor due again at once.

use crate::scheduler::models::TriggerStatus;
use crate::sensors::_helpers::attempts::{defer_sensor, read_sensor};
use crate::sensors::main::read_sensor_cursor::read_sensor_cursor;
use crate::sensors::main::{
    append_evaluation::append_evaluation, commit_cursor::commit_cursor, last_attempt::last_attempt,
};
use crate::sensors::models::{AbandonReason, SensorEvaluationOutcome};
use crate::sensors::types::{Evaluation, Sensor};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, ControlTransaction, LeaseStep, TransactionMode};

pub(in crate::sensors) async fn pending_evaluation<D: Sensor>(
    store: &ControlStore,
    lease: &SchedulerLease,
    evaluation: &Evaluation<D>,
) -> Result<Option<ControlTransaction>, ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "evaluating a sensor",
            run_id: None,
        },
    )
    .await?;
    if evaluation.epoch != lease.epoch {
        return Err(ControlError::Fenced(None));
    }
    let (transaction, previous) = last_attempt::<D>(transaction, evaluation.trigger_id).await?;
    let Some(Ok((previous, terminal))) = previous else {
        return Err(ControlError::Fenced(None));
    };
    if previous.request != *evaluation {
        return Err(ControlError::Fenced(None));
    }
    if terminal.is_some() {
        commit(transaction).await?;
        return Ok(None);
    }
    let (transaction, sensor) = read_sensor::<D>(transaction, evaluation.trigger_id).await?;
    let (transaction, cursor) = read_sensor_cursor(transaction, evaluation.trigger_id).await?;
    let reason = match sensor {
        None => Some(AbandonReason::Republished),
        Some(sensor) if sensor.status != TriggerStatus::Running => Some(AbandonReason::Paused),
        Some(sensor) if sensor.snapshot_id != evaluation.snapshot_id => {
            Some(AbandonReason::Republished)
        }
        Some(_) if cursor != evaluation.cursor => Some(AbandonReason::CursorReset),
        Some(_) => None,
    };
    if let Some(reason) = reason {
        let transaction = append_evaluation(
            transaction,
            evaluation,
            SensorEvaluationOutcome::Abandoned { reason },
        )
        .await?;
        commit(transaction).await?;
        return Ok(None);
    }
    Ok(Some(transaction))
}

pub(in crate::sensors) async fn finish_evaluation<D: Sensor>(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    evaluation: &Evaluation<D>,
    outcome: SensorEvaluationOutcome,
) -> Result<(), ControlError> {
    let cursor = match &outcome {
        SensorEvaluationOutcome::Completed { cursor, .. } => Some(cursor.clone()),
        _ => None,
    };
    let mut transaction = append_evaluation(transaction, evaluation, outcome).await?;
    let delivered = cursor.is_some() && evaluation.event.is_some();
    if let Some(cursor) = cursor {
        transaction = commit_cursor(transaction, evaluation.trigger_id, &cursor).await?;
        transaction = D::delivered(transaction, evaluation).await?;
    }
    let next = if delivered {
        transaction.now
    } else {
        evaluation.requested_at + evaluation.definition.interval()
    };
    let transaction = defer_sensor(transaction, evaluation.trigger_id, next).await?;
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "evaluating a sensor",
                run_id: None,
            },
        )
        .await?,
    )
    .await
}
