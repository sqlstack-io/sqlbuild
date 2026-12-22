use crate::sensors::models::{SensorEvaluationFact, SensorEvaluationOutcome};
use crate::sensors::types::{Evaluation, Sensor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use uuid::Uuid;
pub async fn append_evaluation<D: Sensor>(
    transaction: ControlTransaction,
    request: &Evaluation<D>,
    outcome: SensorEvaluationOutcome,
) -> Result<ControlTransaction, ControlError> {
    let phase = outcome.phase();
    let event_id = Uuid::new_v5(&request.evaluation_id, phase.as_bytes());
    let occurred_at = transaction.now;
    let fact = SensorEvaluationFact {
        request: request.clone(),
        outcome,
    };
    let subject = request
        .event
        .as_ref()
        .map(|event| D::subject(event).to_owned());
    let (mut transaction, _) = query(transaction,
        "INSERT INTO {prefix}sensor_evaluation_events (event_id,evaluation_id,trigger_id,phase,occurred_at,fact_json,subject_event_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
        vec![Parameter::Id(event_id), Parameter::Id(request.evaluation_id), Parameter::Id(request.trigger_id),
            Parameter::Text(phase.into()), Parameter::Time(occurred_at), Parameter::Json(json!(fact)),
            Parameter::OptionalText(subject)]).await?;
    transaction
        .changes
        .insert(D::trigger_change(request.trigger_id));
    Ok(transaction)
}
