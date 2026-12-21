//! Page only active schedules. The host decodes the complete stored definition, including its validation rules.
use crate::platform::models::WatchdogTrigger;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

pub async fn running_schedules<D: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    after: Option<Uuid>,
) -> Result<(ControlTransaction, Vec<WatchdogTrigger<D>>), ControlError> {
    let cursor = after.map_or("", |_| "AND t.trigger_id>$1");
    query_records(
        transaction,
        &format!(
            "SELECT t.trigger_id, t.definition_json, s.next_due_at \
         FROM {{prefix}}triggers t JOIN {{prefix}}trigger_state s ON s.trigger_id=t.trigger_id \
         JOIN {{prefix}}locations l ON l.location_id=t.location_id \
         WHERE t.kind='schedule' AND s.status='running' AND t.removed_in_snapshot_id IS NULL AND l.archived_at IS NULL \
         {cursor} ORDER BY t.trigger_id LIMIT 100"
        ),
        after.into_iter().map(Parameter::Id).collect(),
    )
    .await
}
