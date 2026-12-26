//! A sensor's function runs on its location; only this location-scoped work crosses to it, and only data comes back.

use chrono::TimeDelta;
use serde_json::json;

use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkRequest};
use crate::sensors::constants::SENSOR_WORK_GRACE_SECONDS;
use crate::sensors::types::SensorEvaluationRequest;
use dagnet_server::sensor_results::main::apply_sensor_result::apply_sensor_result;
use dagnet_server::sensors::models::{AbandonReason, SensorEvaluationOutcome};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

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
    let expires_at = evaluation.requested_at
        + TimeDelta::seconds(
            i64::from(evaluation.definition.timeout_seconds.get()) + SENSOR_WORK_GRACE_SECONDS,
        );
    let (transaction, _) = query(transaction,
        "INSERT INTO sqb_location_work \
         (request_id,location_id,target,snapshot_id,generation,request_json,requested_by,requested_at,expires_at) \
         SELECT $1,$2,$3,snapshot_id,generation,$4,'system:sensor',$5,$6 FROM sqb_snapshots WHERE snapshot_id=$7",
        vec![Parameter::Id(request.request_id), Parameter::Id(request.location_id), Parameter::Text(request.target.clone()),
            Parameter::Json(json!(request)), Parameter::Time(evaluation.requested_at),
            Parameter::Time(expires_at), Parameter::Id(evaluation.snapshot_id)]).await?;
    Ok(transaction)
}

pub(crate) async fn read_evaluation_result(
    transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
) -> Result<(ControlTransaction, Option<SensorEvaluationOutcome>), ControlError> {
    let (transaction, work) = read_location_work(transaction, evaluation.evaluation_id).await?;
    let work = work.ok_or_else(|| ControlError::Invalid("sensor has no location work".into()))?;
    if work.record.result_json.is_none() {
        let expired = work.record.expires_at <= transaction.now;
        return Ok((
            transaction,
            expired.then_some(SensorEvaluationOutcome::Abandoned {
                reason: AbandonReason::Unanswered,
            }),
        ));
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
