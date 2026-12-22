use crate::events::_helpers::event_history::read_event;
use crate::events::models::{PlatformEventEnvelope, StoredPlatformEvent, UnreadableRow};
use serde::de::DeserializeOwned;
/// The row's event, or what is known about it and why it can't be read.
pub fn read_stored_event<E: DeserializeOwned>(
    row: StoredPlatformEvent,
) -> Result<PlatformEventEnvelope<E>, Box<UnreadableRow>> {
    read_event(row)
}
