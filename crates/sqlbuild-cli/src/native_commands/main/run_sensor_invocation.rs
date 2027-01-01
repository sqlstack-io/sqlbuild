use crate::native_commands::_helpers::location::sensor_function::run_sensor_function;
use crate::native_commands::_helpers::sensor_trial::events::trial_events;
use crate::native_commands::main::effective_target::effective_target;
use crate::native_commands::models::LocationServe;
use dagnet_commands::argv::models::Namespace;
use dagnet_commands::sensor::models::{
    EventSource, SensorHost, SensorTrialArguments, TrialEvent, TrialEvents,
};
use dagnet_server::sensors::models::SensorFunctionOutcome;
use dagnet_store::store::errors::ControlError;
use serde_json::json;
use sqlbuild_orchestration::sensors::constants::TRY_SENSOR_REQUEST;
use sqlbuild_orchestration::sensors::models::{SensorCondition, SensorEvent, SensorTrial};
use std::path::Path;
use uuid::Uuid;

pub(crate) fn run_sensor_invocation(namespace: &Namespace, script: Option<&Path>) -> Option<i32> {
    dagnet_commands::sensor::main::run_sensor_invocation::run_sensor_invocation(
        SensorHost {
            login: crate::person_login::constants::LOGIN_HOST,
            store: ".sqlbuild/control.sqlite3",
            effective_target,
            trial_events: read_events,
        },
        (namespace, script),
        call_sensor,
    )
}

fn read_events(trial: &SensorTrialArguments) -> Result<(Uuid, TrialEvents<SensorEvent>), String> {
    let (location, events) = trial_events(trial)?;
    Ok((
        location,
        TrialEvents {
            sensor: events.sensor,
            function: events.function,
            polling: events.when.is_none(),
            run_events: matches!(events.when, Some(SensorCondition::RunEvent { .. })),
            timeout_seconds: events.timeout_seconds,
            events: events
                .events
                .into_iter()
                .map(|event| TrialEvent {
                    id: event.id().to_owned(),
                    occurred_at: event.occurred_at(),
                    summary: event.summary(),
                    payload: event,
                })
                .collect(),
        },
    ))
}
async fn call_sensor(
    (trial, script): (&SensorTrialArguments, &Path),
    (location_id, event, timeout_seconds): (Uuid, Option<&SensorEvent>, u32),
) -> Result<Option<SensorFunctionOutcome>, ControlError> {
    let options = LocationServe {
        checkout: None,
        project_dir: trial.project_dir.clone(),
        server_url: match &trial.source {
            EventSource::Server { origin, .. } => origin.clone(),
            EventSource::Development { .. } => String::new(),
        },
        location_id,
        target: trial.target.clone(),
        image_id: None,
        metadata_reconcile_seconds: 0,
        recall_delivery_seconds: None,
        safety_sync_seconds: 0,
        sync_retry_seconds: crate::native_commands::constants::METADATA_POLL_SECONDS,
        dev_events: false,
        plan_slots: 1,
    };
    let request = json!({
        TRY_SENSOR_REQUEST: SensorTrial {
            sensor: trial.sensor.clone(),
            target: trial.target.clone(),
            event: event.cloned(),
        },
    });
    run_sensor_function(
        (&options, script),
        (&request, timeout_seconds),
        std::future::pending::<Result<(), ControlError>>(),
    )
    .await
}
