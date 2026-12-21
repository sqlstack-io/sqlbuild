//! Every tick's result uses the same lease, snapshot, cursor and terminal boundary; a delivered event makes the sensor due again at once.

use chrono::TimeDelta;

use crate::sensors::_helpers::ticks::attempts::{defer_sensor, last_attempt, read_sensor};
use crate::sensors::_helpers::ticks::facts::{append_evaluation, commit_cursor, record_delivery};
use crate::sensors::main::read_sensor_cursor::read_sensor_cursor;
use crate::sensors::models::{AbandonReason, SensorEvaluationOutcome, SensorEvaluationRequest};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::scheduler::models::TriggerStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, ControlTransaction, LeaseStep, TransactionMode};

pub(crate) async fn pending_evaluation(
    store: &ControlStore,
    lease: &SchedulerLease,
    evaluation: &SensorEvaluationRequest,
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
    let (transaction, previous) = last_attempt(transaction, evaluation.trigger_id).await?;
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
    let (transaction, sensor) = read_sensor(transaction, evaluation.trigger_id).await?;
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

pub(crate) async fn finish_evaluation(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    evaluation: &SensorEvaluationRequest,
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
        transaction = record_delivery(transaction, evaluation).await?;
    }
    let next = if delivered {
        transaction.now
    } else {
        evaluation.requested_at
            + TimeDelta::seconds(i64::from(
                evaluation.definition.minimum_interval_seconds.get(),
            ))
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
