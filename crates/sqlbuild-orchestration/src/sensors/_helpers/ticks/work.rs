//! A sensor's function runs on its location; only this location-scoped work crosses to it, and only data comes back.

use crate::platform::types::StoredLocationWork;
use dagnet_server::sensor_results::main::insert_sensor_work::insert_sensor_work;
use serde_json::json;

use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkRequest};
use crate::sensors::types::SensorEvaluationRequest;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_server::sensor_results::main::apply_sensor_result::apply_sensor_result;
use dagnet_server::sensors::models::{AbandonReason, SensorEvaluationOutcome};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn request_evaluation_work(
    transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
) -> Result<ControlTransaction, ControlError> {
    let request = LocationWorkRequest {
        request_id: evaluation.evaluation_id,
        location_id: evaluation.location_id,
        target: evaluation.target.clone(),
        reason: format!("Run sensor {}", evaluation.sensor),
        work: LocationWork::EvaluateSensor {
            evaluation: Box::new(evaluation.clone()),
        },
    };
    insert_sensor_work(transaction, evaluation, json!(request)).await
}

pub(crate) async fn read_evaluation_result(
    transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
) -> Result<(ControlTransaction, Option<SensorEvaluationOutcome>), ControlError> {
    let (transaction, work) =
        read_location_work::<StoredLocationWork>(transaction, evaluation.evaluation_id).await?;
    let work = work.ok_or_else(|| ControlError::Invalid("sensor has no location work".into()))?;
    if work.record.result_json.is_none() {
        let outcome = SensorEvaluationOutcome::unanswered(work.record.expires_at, transaction.now);
        return Ok((transaction, outcome));
    }
    match work.record.result_json.map(|result| result.outcome) {
        Some(LocationWorkOutcome::SensorEvaluation { outcome }) => {
            apply_sensor_result(transaction, evaluation, outcome).await
        }
        Some(LocationWorkOutcome::Superseded {}) => Ok((
            transaction,
            Some(SensorEvaluationOutcome::Abandoned {
                reason: AbandonReason::Superseded,
            }),
        )),
        _ => Err(ControlError::Invalid(
            "sensor has an invalid location result".into(),
        )),
    }
}
