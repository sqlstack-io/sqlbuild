//! Coalesce source edits and retain the last good publication across isolated compiler failures.
use crate::native_commands::_helpers::location::{
    execution::report_location_health, held_copy::remove_stale_copies,
};
use crate::native_commands::main::_serve_generation::serve_generation;
use crate::native_commands::models::LocationServe;
use dagnet_commands::argv::models::Stream;
use dagnet_commands::location::main::location_heartbeats::location_heartbeats;
use dagnet_commands::roles::main::shutdown_signal::shutdown_signal;
use dagnet_commands::terminal::main::write_output::write_output;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use std::path::Path;
use uuid::Uuid;

pub(super) async fn run_location(
    options: LocationServe,
    script: &Path,
    bearer: &str,
) -> Result<(), ControlError> {
    remove_stale_copies(&std::env::temp_dir(), &options);
    let session_id = Uuid::now_v7();
    let client = connect_location_work((&options.server_url, bearer), options.location_id)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let uploads = !options.dev_events
        && client
            .uploads(&options.target)
            .await
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mode = if uploads {
        "uploaded checkouts (artifact_store configured)"
    } else {
        "watching project inputs (artifact_store not configured)"
    };
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Starting code location for {}: {mode}...\n", options.target),
    )]));
    if !uploads {
        return serve_generation(options, script, bearer, (client, session_id)).await;
    }
    use crate::native_commands::_helpers::location::checkout::{compile, next_upload, pin};
    let mut active = match client
        .active_checkout(&options.target)
        .await
        .map_err(|error| ControlError::Invalid(error.to_string()))?
    {
        Some((record, source, locations)) => {
            let checkout =
                source.map(
                    |source| sqlbuild_orchestration::platform::models::Checkout {
                        snapshot_id: record.snapshot_id,
                        source,
                    },
                );
            match checkout {
                Some(checkout) => {
                    compile(&options, script, &checkout, record.generation)
                        .await?
                        .0
                }
                None => {
                    let mut pinned = pin(&options, script, record.generation, None).await?;
                    if let Some(active) = pinned.checkout.as_mut() {
                        active.locations = locations;
                    }
                    pinned
                }
            }
        }
        None => tokio::select! {
            result = shutdown_signal() => return result,
            result = location_heartbeats(|| report_location_health(&options, bearer, session_id, sqlbuild_orchestration::platform::models::LocationHealth::Heartbeat {})) => return result,
            first = next_upload(&options, script, &client, 1) => first?,
        },
    };
    loop {
        let generation = active
            .checkout
            .as_ref()
            .and_then(|checkout| checkout.generation.checked_add(1))
            .ok_or_else(|| ControlError::Invalid("No next generation available".into()))?;
        active = tokio::select! {
            result = serve_generation(active, script, bearer, (client.clone(), session_id)) => return result,
            next = next_upload(&options, script, &client, generation) => next?,
        };
    }
}
