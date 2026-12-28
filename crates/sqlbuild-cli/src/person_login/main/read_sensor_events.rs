//! A saved person session can read a published sensor's events for `sqb sensor try`; reading changes nothing.
use dagnet_commands::person_login::main::with_person_session::with_person_session;

use std::path::Path;

use dagnet_server::scheduler::models::SensorEventChoice;
use sqlbuild_orchestration::sensors::models::SensorTrialEvents;
use uuid::Uuid;

use crate::person_login::_helpers::transport;

/// The published sensor and the events `choice` picks, read with the saved session for `server`.
pub(crate) fn read_sensor_events(
    server: (&str, Option<&Path>, bool),
    (location, target, name): (Uuid, &str, &str),
    choice: &SensorEventChoice,
) -> Result<SensorTrialEvents, std::io::Error> {
    with_person_session(
        crate::person_login::constants::LOGIN_HOST,
        server,
        async |client, credential| {
            transport::sensor_events(client, credential, (location, target, name), choice).await
        },
    )
}
