use crate::events::constants::SKIPPED_TRIGGER_EVENTS;
use crate::events::models::PlatformEventEnvelope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
/// The newest `event_type` platform events, newest first; each trigger's first is the one that counts.
pub async fn newest_events<E: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    event_type: &str,
) -> Result<(ControlTransaction, Vec<PlatformEventEnvelope<E>>), ControlError> {
    query_records(
        transaction,
        "SELECT storage_id,event_id,occurred_at,payload FROM recall_events WHERE producer='platform' \
         AND event_type=$2 ORDER BY storage_id DESC LIMIT $1",
        vec![
            Parameter::Integer(SKIPPED_TRIGGER_EVENTS),
            Parameter::Text(event_type.to_owned()),
        ],
    )
    .await
}
