//! The published sensor and its chosen events, from a server or the local `sqb dev` store.

use dagnet_auth::credentials::main::locations::find_development_location::find_development_location;
use sqlbuild_orchestration::control_store::main::open_store::open_store;
use sqlbuild_orchestration::sensors::main::read_sensor_events::read_sensor_events as read_store_events;
use sqlbuild_orchestration::sensors::models::SensorTrialEvents;
use uuid::Uuid;

use crate::person_login::main::read_sensor_events::read_sensor_events;
use dagnet_commands::sensor::models::{EventSource, SensorTrialArguments};

/// The location the events belong to, and the sensor with the events the trial chose.
pub(crate) fn trial_events(
    trial: &SensorTrialArguments,
) -> Result<(Uuid, SensorTrialEvents), String> {
    match &trial.source {
        EventSource::Server {
            origin,
            ca,
            location_id,
            allow_http_login,
        } => read_sensor_events(
            (origin, ca.as_deref(), *allow_http_login),
            (*location_id, &trial.target, &trial.sensor),
            &trial.choice,
        )
        .map(|events| (*location_id, events))
        .map_err(|error| error.to_string()),
        EventSource::Development { store_url } => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?
            .block_on(development_events(trial, store_url)),
    }
}

async fn development_events(
    trial: &SensorTrialArguments,
    store_url: &str,
) -> Result<(Uuid, SensorTrialEvents), String> {
    let store = open_store(store_url)
        .await
        .map_err(|error| format!("can't open the sqb dev store at {store_url}: {error}"))?;
    let project = trial.project_dir.to_string_lossy();
    let location_id = find_development_location(&store, &trial.target, |path| path == project)
        .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| {
        format!(
            "the sqb dev store at {store_url} has no location for this project and target {}; start sqb dev, or pass --server",
            trial.target
        )
    })?;
    let events = read_store_events(
        &store,
        ((location_id, &trial.target), (&trial.sensor, &trial.choice)),
        None,
    )
    .await
    .map_err(|error| error.to_string())??;
    Ok((location_id, events))
}
