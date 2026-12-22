//! Sensor evaluation phases are recorded once; the latest cursor lives on the trigger's state.

use std::collections::BTreeSet;

use dagnet_core::digest::main::sha256_hex::sha256_hex;

use uuid::Uuid;

use crate::sensors::models::{SensorDefinition, SensorEvent};
use crate::sensors::types::SensorEvaluationRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Evaluations record the fingerprint of the definition they ran, so a later definition shows as changed; where it is written and what a resume does are not part of it.
pub(crate) fn definition_fingerprint(
    definition: &SensorDefinition,
) -> Result<String, ControlError> {
    let behaviour: SensorDefinition = SensorDefinition {
        targets: BTreeSet::new(),
        declared_at: None,
        on_resume: None,
        ..definition.clone()
    };
    Ok(sha256_hex(&serde_json::to_vec(&behaviour).map_err(
        |error| ControlError::Invalid(error.to_string()),
    )?))
}

/// Record that the sensor handled a source event, which has no storage order for its cursor to pass.
pub(crate) async fn record_delivery(
    transaction: ControlTransaction,
    request: &SensorEvaluationRequest,
) -> Result<ControlTransaction, ControlError> {
    let Some(event @ (SensorEvent::SourceNewData { .. } | SensorEvent::SourceStale { .. })) =
        &request.event
    else {
        return Ok(transaction);
    };
    record_delivered(transaction, request.trigger_id, event.id()).await
}

/// Record that the sensor handled the source event `event_id`, so no tick delivers it again.
pub(crate) async fn record_delivered(
    transaction: ControlTransaction,
    trigger_id: Uuid,
    event_id: &str,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_sensor_deliveries (trigger_id,event_id) VALUES ($1,$2) \
         ON CONFLICT (trigger_id,event_id) DO NOTHING",
        vec![Parameter::Id(trigger_id), Parameter::Text(event_id.into())],
    )
    .await?;
    Ok(transaction)
}
