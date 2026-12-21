use crate::api::models::DefaultRole;
use crate::api::types::ChangeWatch;
use crate::events::_helpers::event_history::{Visibility, event_history};
use crate::events::models::{
    PersonPlatformEvent, PersonPlatformEventPage, PlatformEvent, UnreadablePlatformEvent,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use uuid::Uuid;
/// Newest first: one scan of `limit` stored events, keeping those the person may see, so a page can be empty yet continue; events that can't be read are listed apart.
pub async fn list_person_platform_events<
    S: DeserializeOwned,
    F: DeserializeOwned,
    W: ChangeWatch,
>(
    store: &ControlStore,
    principal_id: Uuid,
    page: (Option<i64>, u32),
    default_role: DefaultRole,
) -> Result<PersonPlatformEventPage<PersonPlatformEvent<PlatformEvent<S, F>>>, ControlError> {
    let (transaction, scan) =
        event_history(begin(store, TransactionMode::Read).await?, page).await?;
    commit(transaction).await?;
    let mut visibility = Visibility {
        store,
        person: (principal_id, default_role),
        listed: BTreeMap::new(),
    };
    let mut events: Vec<PersonPlatformEvent<PlatformEvent<S, F>>> = Vec::new();
    for event in scan.events {
        let scope = (event.location_id, event.target.clone());
        if visibility.shown::<W>(scope).await? {
            events.push(event);
        }
    }
    let mut unreadable: Vec<UnreadablePlatformEvent> = Vec::new();
    for item in scan.unreadable {
        let scope = (item.location_id, item.target.clone());
        if visibility.shown::<W>(scope).await? {
            unreadable.push(item);
        }
    }
    Ok(PersonPlatformEventPage {
        events,
        before: scan.before,
        unreadable,
    })
}
