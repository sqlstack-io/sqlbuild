use crate::scheduler::models::{SensorResume, TriggerStatus};
use crate::sensors::models::SensorCursor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::types::Row;
use serde_json::{Value, json};
/// None preserves the stored cursor; a deployment that skips backlog must also retire its outstanding request, even for a polling sensor.
pub fn deployment_skip(
    (listens, status, on_resume): (bool, TriggerStatus, Option<SensorResume>),
    old: Option<&Row>,
    newest: i64,
) -> Result<Option<Value>, ControlError> {
    if let Some(row) = old {
        let starts_listening = listens
            && row["definition_json"]
                .get("when")
                .is_none_or(Value::is_null);
        let turns_on = row["status_override"].is_null()
            && row["status"].as_str() == Some(TriggerStatus::Paused.as_str())
            && status == TriggerStatus::Running;
        if !starts_listening
            && !(turns_on && on_resume.unwrap_or(SensorResume::Skip) == SensorResume::Skip)
        {
            return Ok(None);
        }
    }
    let mut cursor: SensorCursor = old
        .map(|row| &row["cursor_json"])
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?
        .unwrap_or_default();
    if !listens {
        return Ok(Some(Value::Null));
    }
    cursor.event_storage_id = cursor.event_storage_id.max(newest);
    Ok(Some(json!(cursor)))
}
