//! Indexed reads recover attempts and schedule projections without mutable phase transitions.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::sensors::models::{DueSensor, SensorCursor, SensorEvaluationFact};
use crate::sensors::types::{LastAttempt, Sensor};

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

const SENSOR: &str = "SELECT t.trigger_id,t.name,t.location_id,t.target,t.snapshot_id,t.definition_json,s.status,s.cursor_json \
         FROM {prefix}triggers t JOIN {prefix}trigger_state s ON s.trigger_id=t.trigger_id \
         JOIN {prefix}locations l ON l.location_id=t.location_id WHERE t.trigger_id=$1 AND t.kind='sensor' \
         AND t.removed_in_snapshot_id IS NULL AND l.archived_at IS NULL";

pub(in crate::sensors) const ATTEMPT: &str = "SELECT e.fact_json, (SELECT terminal.phase FROM {prefix}sensor_evaluation_events terminal \
         WHERE terminal.evaluation_id=e.evaluation_id AND terminal.phase<>'requested' LIMIT 1) AS terminal \
         FROM {prefix}sensor_evaluation_events e WHERE e.trigger_id=$1 AND e.phase='requested' \
         ORDER BY e.occurred_at DESC, e.evaluation_id DESC LIMIT 1";

/// Read the state a new tick must validate in a single writer round trip.
pub(in crate::sensors) async fn tick_state<D: Sensor>(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<
    (
        ControlTransaction,
        Option<(DueSensor<D>, SensorCursor, Option<LastAttempt<D>>)>,
    ),
    ControlError,
> {
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT s.*, a.* FROM ({SENSOR}) s LEFT JOIN ({ATTEMPT}) a ON TRUE"),
        vec![Parameter::Id(trigger_id)],
    )
    .await?;
    let Some(mut row) = rows.into_iter().next() else {
        return Ok((transaction, None));
    };
    let previous = (!row["fact_json"].is_null()).then(|| decoded_attempt(&row));
    let cursor = row
        .remove("cursor_json")
        .filter(|value| !value.is_null())
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?
        .unwrap_or_default();
    Ok((transaction, Some((D::decode(row)?, cursor, previous))))
}

/// The due sensor; a published definition that no longer decodes is `ControlError::UnreadableSnapshot`, which skips only this sensor.
pub(in crate::sensors) async fn read_sensor<D: Sensor>(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<(ControlTransaction, Option<DueSensor<D>>), ControlError> {
    let (transaction, rows) = query(transaction, SENSOR, vec![Parameter::Id(trigger_id)]).await?;
    let sensor = rows.into_iter().next().map(D::decode).transpose()?;
    Ok((transaction, sensor))
}

pub(in crate::sensors) async fn defer_sensor(
    transaction: ControlTransaction,
    trigger_id: Uuid,
    next: DateTime<Utc>,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}trigger_state SET next_due_at=$1 WHERE trigger_id=$2 \
         AND next_due_at IS DISTINCT FROM $1",
        vec![Parameter::Time(next), Parameter::Id(trigger_id)],
    )
    .await?;
    Ok(transaction)
}
/// One requested evaluation row as a fact and its terminal phase, or why its fact no longer decodes.
pub(in crate::sensors) fn decoded_attempt<D: Sensor>(row: &Row) -> LastAttempt<D> {
    match serde_json::from_value::<SensorEvaluationFact<D, D::Event>>(row["fact_json"].clone()) {
        Ok(fact) => Ok((fact, row["terminal"].as_str().map(str::to_owned))),
        Err(error) => Err(error.to_string()),
    }
}
