//! The events a sensor's condition matches, from a store the caller owns outright, such as the local `sqb dev` store.

use uuid::Uuid;

use crate::sensors::_helpers::events::trial::sensor_events;
use crate::sensors::models::SensorTrialEvents;
use dagnet_server::scheduler::models::SensorEventChoice;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// The chosen events from a store the caller owns outright, such as the local `sqb dev` store.
pub async fn read_sensor_events(
    store: &ControlStore,
    ((location_id, target), (name, choice)): ((Uuid, &str), (&str, &SensorEventChoice)),
    origin: Option<&str>,
) -> Result<Result<SensorTrialEvents, String>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, events) =
        sensor_events(transaction, ((location_id, target), (name, choice)), origin).await?;
    commit(transaction).await?;
    Ok(events)
}
