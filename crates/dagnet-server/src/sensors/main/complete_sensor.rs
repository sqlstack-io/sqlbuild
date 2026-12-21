//! A location's result cannot queue runs or advance a cursor until the fenced scheduler commits it.

use chrono::TimeDelta;

use crate::sensors::_helpers::attempts::defer_sensor;
use crate::sensors::_helpers::completion::{finish_evaluation, pending_evaluation};
use crate::sensors::constants::SENSOR_RESULT_RECHECK_SECONDS;
use crate::sensors::models::SensorEvaluationOutcome;
use crate::sensors::types::{Evaluation, Sensor};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, LeaseStep};

/// Apply the location's answer to the tick, if it has one yet; the runs it started.
pub async fn complete_sensor<D: Sensor>(
    store: &ControlStore,
    lease: &SchedulerLease,
    evaluation: &Evaluation<D>,
) -> Result<usize, ControlError> {
    let Some(transaction) = pending_evaluation(store, lease, evaluation).await? else {
        return Ok(0);
    };
    let (transaction, outcome) = D::result(transaction, evaluation).await?;
    let Some(outcome) = outcome else {
        let next = transaction.now + TimeDelta::seconds(SENSOR_RESULT_RECHECK_SECONDS);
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
        .await?;
        return Ok(0);
    };
    let count = match &outcome {
        SensorEvaluationOutcome::Completed { run_ids, .. } => run_ids.len(),
        _ => 0,
    };
    finish_evaluation(transaction, lease, evaluation, outcome).await?;
    Ok(count)
}
