//! Stored events webhook delivery or a platform sensor skipped because they can't be read, while they are kept, still can't be read and nobody dismissed them.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::acknowledgements::_helpers::skips::skips_with_dismissals;
use crate::acknowledgements::models::{ActiveLocation, SkippedEvent};
use crate::acknowledgements::types::AcknowledgementHost;
use crate::events::models::PlatformEvent;

use crate::events::main::read_stored_event::read_stored_event;
use crate::events::models::StoredPlatformEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Each recorded skip, newest first, whose event is still stored, still can't be read and isn't dismissed; one at an archived location is dropped.
pub async fn skipped_events<A: AcknowledgementHost>(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<SkippedEvent>), ControlError> {
    let (transaction, recorded) = skips_with_dismissals::<A>(transaction).await?;
    let skipped: Vec<SkippedEvent> = recorded
        .into_iter()
        .filter_map(|(event, dismissed)| (!dismissed).then_some(event))
        .collect();
    if skipped.is_empty() {
        return Ok((transaction, skipped));
    }
    open_skips::<A>(transaction, skipped).await
}

/// The skips whose event is still stored and still can't be read, with their location's name.
async fn open_skips<A: AcknowledgementHost>(
    transaction: ControlTransaction,
    skipped: Vec<SkippedEvent>,
) -> Result<(ControlTransaction, Vec<SkippedEvent>), ControlError> {
    let (transaction, rows): (ControlTransaction, Vec<StoredPlatformEvent>) = query_records(
        transaction,
        &format!(
            "SELECT storage_id,event_id,occurred_at,event_type,payload FROM recall_events \
             WHERE storage_id IN ({})",
            Parameter::placeholders(1..=skipped.len())
        ),
        skipped
            .iter()
            .map(|event| Parameter::Integer(event.storage_id))
            .collect(),
    )
    .await?;
    let unreadable: BTreeMap<i64, Uuid> = rows
        .into_iter()
        .filter_map(|row| {
            read_stored_event::<PlatformEvent<A::LocationState, A::RunFailure>>(row).err()
        })
        .map(|row| (row.event.storage_id, row.event.event_id))
        .collect();
    let (transaction, locations) = query(
        transaction,
        "SELECT location_id, name FROM {prefix}locations WHERE archived_at IS NULL",
        vec![],
    )
    .await?;
    let mut names: BTreeMap<Uuid, String> = BTreeMap::new();
    for location in locations {
        let location: ActiveLocation = decode_row(location)?;
        names.insert(location.location_id, location.name);
    }
    let open: Vec<SkippedEvent> = skipped
        .into_iter()
        .filter(|event| unreadable.get(&event.storage_id) == Some(&event.event_id))
        .filter_map(|mut event| {
            if let Some(location_id) = event.location_id {
                event.location_name = Some(names.get(&location_id)?.clone());
            }
            Some(event)
        })
        .collect();
    Ok((transaction, open))
}
