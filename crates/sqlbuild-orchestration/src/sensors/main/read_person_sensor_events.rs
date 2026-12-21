//! The events a sensor's condition matches, for `sqb sensor try` by a person who may list the target.

use uuid::Uuid;

use crate::sensors::_helpers::events::trial::sensor_events;
use crate::sensors::models::SensorTrialEvents;
use crate::snapshots::main::reads::listing_read::listing_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::scheduler::models::SensorEventChoice;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The chosen events of the published sensor, or why there are none to choose; for a person who may list the target.
pub async fn read_person_sensor_events(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), (name, choice)): ((Uuid, &str), (&str, &SensorEventChoice)),
    (default_role, origin): (DefaultRole, Option<&str>),
) -> Result<Result<SensorTrialEvents, String>, ControlError> {
    let events = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, _| {
            sensor_events(transaction, ((location_id, target), (name, choice)), origin)
        },
    )
    .await?;
    Ok(events)
}
