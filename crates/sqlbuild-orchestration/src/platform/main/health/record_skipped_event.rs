//! Webhook delivery and platform sensors record a stored event they skip because it can't be read, once per event.

use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::types::PlatformEvent;
use dagnet_server::events::main::scope_skipped_event::scope_skipped_event;
use dagnet_server::events::models::UnreadableRow;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Record the skipped event with its location target, its own or its trigger's or run's; skipping it again, by any reader or release, adds nothing.
pub(crate) async fn record_skipped_event(
    transaction: ControlTransaction,
    row: UnreadableRow,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, item) = scope_skipped_event(transaction, row).await?;
    let episode = PlatformEvent::UnreadableEventSkipped {
        storage_id: item.storage_id,
        event_id: item.event_id,
        event_type: item.event_type.clone(),
        location_id: None,
        target: None,
        reason: String::new(),
    };
    let event = PlatformEvent::UnreadableEventSkipped {
        storage_id: item.storage_id,
        event_id: item.event_id,
        event_type: item.event_type,
        location_id: item.location_id,
        target: item.target,
        reason: item.error,
    };
    record_trigger_problem(transaction, (event, Some(episode), None)).await
}
