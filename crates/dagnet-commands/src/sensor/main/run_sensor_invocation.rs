use crate::argv::main::text::text;
use crate::argv::models::{Namespace, Stream};
use crate::sensor::_helpers::arguments::trial_arguments;
use crate::sensor::_helpers::report::{call_warning, event_listing, outcome_report};
use crate::sensor::constants::{SENSOR_COMMAND, SENSOR_FAILED_EXIT, SENSOR_USAGE_EXIT};
use crate::sensor::models::{SensorHost, SensorTrialArguments};
use crate::terminal::main::write_output::write_output;
use dagnet_server::scheduler::models::SensorEventChoice;
use dagnet_server::sensors::models::SensorFunctionOutcome;
use dagnet_store::store::errors::ControlError;
use std::path::Path;
use uuid::Uuid;
/// The exit status of `sensor`, or `None` for another command; `script` starts the project's interpreter.
pub fn run_sensor_invocation<E>(
    host: SensorHost<E>,
    (namespace, script): (&Namespace, Option<&Path>),
    call: impl AsyncFnOnce(
        (&SensorTrialArguments, &Path),
        (Uuid, Option<&E>, u32),
    ) -> Result<Option<SensorFunctionOutcome>, ControlError>,
) -> Option<i32> {
    let SensorHost {
        program,
        store,
        effective_target,
        trial_events,
    } = host;
    if text(namespace, "command").as_deref() != Some(SENSOR_COMMAND) {
        return None;
    }
    let trial = match trial_arguments(namespace, store, effective_target) {
        Ok(trial) => trial,
        Err(message) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("{program} sensor: error: {message}\n"),
            )]));
            return Some(SENSOR_USAGE_EXIT);
        }
    };
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Reading sensor {}'s events…\n", trial.sensor),
    )]));
    let read = match trial_events(&trial) {
        Ok(read) => read,
        Err(message) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Reading sensor events failed: {message}\n"),
            )]));
            return Some(SENSOR_FAILED_EXIT);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Sensor try failed: {error}\n"),
            )]));
            return Some(SENSOR_FAILED_EXIT);
        }
    };
    let (location_id, events) = read;
    Some(runtime.block_on(async {
        if matches!(trial.choice, SensorEventChoice::Recent { .. }) {
            drop(write_output(&[
                (Stream::Stdout, &event_listing(program, &events)),
                (Stream::Stderr, "Sensor events read successfully\n"),
            ]));
            return 0;
        }
        let event = events.events.first();
        if !events.polling && event.is_none() {
            drop(write_output(&[(
                Stream::Stderr,
                &format!(
                    "No events match {}'s condition, so there is nothing to call it with.\n",
                    events.sensor
                ),
            )]));
            return SENSOR_FAILED_EXIT;
        }
        let Some(script) = script else {
            drop(write_output(&[(
                Stream::Stderr,
                "Sensor try failed: the Python CLI that runs project code is missing\n",
            )]));
            return SENSOR_FAILED_EXIT;
        };
        drop(write_output(&[(
            Stream::Stderr,
            &call_warning(&events, (event, &trial.target)),
        )]));
        let outcome = call(
            (&trial, script),
            (
                location_id,
                event.map(|e| &e.payload),
                events.timeout_seconds,
            ),
        )
        .await;
        match outcome {
            Ok(Some(outcome)) => {
                let (report, code) = outcome_report(&outcome, events.timeout_seconds);
                drop(write_output(&[(Stream::Stdout, &report)]));
                code
            }
            Ok(None) => SENSOR_FAILED_EXIT,
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("Sensor try failed: {error}\n"),
                )]));
                SENSOR_FAILED_EXIT
            }
        }
    }))
}
