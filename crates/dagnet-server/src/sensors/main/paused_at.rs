use chrono::{DateTime, Utc};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// When an operator paused the sensor, if their pause is its newest on, off or reset change; `None` when its code pauses it.
pub async fn paused_at(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT occurred_at, scope_json -> 'request' -> 'change' ->> 'kind' AS kind FROM {prefix}security_audit \
         WHERE action='trigger.changed' AND scope_json ->> 'trigger_id'=$1 \
         AND scope_json -> 'request' -> 'change' ->> 'kind' IN ('enable','pause','reset_default') \
         ORDER BY occurred_at DESC, event_id DESC LIMIT 1",
        vec![Parameter::Text(trigger_id.to_string())],
    )
    .await?;
    let paused = rows
        .into_iter()
        .find(|row| row["kind"].as_str() == Some("pause"))
        .map(|row| serde_json::from_value(row["occurred_at"].clone()))
        .transpose()
        .map_err(|error| ControlError::Schema(format!("trigger change time: {error}")))?;
    Ok((transaction, paused))
}
