//! Coalesce source edits and retain the last good publication across isolated compiler failures.
use crate::native_commands::_helpers::location::{
    execution::report_location_health, held_copy::remove_stale_copies,
};
use crate::native_commands::main::_serve_generation::serve_generation;
use crate::native_commands::models::LocationServe;
use dagnet_api::api::errors::ClientError;
use dagnet_commands::argv::models::Stream;
use dagnet_commands::location::main::location_heartbeats::location_heartbeats;
use dagnet_commands::roles::main::shutdown_signal::shutdown_signal;
use dagnet_commands::terminal::main::write_output::write_output;
use dagnet_core::redaction::main::redact_error_text::redact_error_text;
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
        && tokio::select! {
            result = shutdown_signal() => return result,
            uploads = retried(|| client.uploads(&options.target)) => uploads?,
        };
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
    let active = tokio::select! {
        result = shutdown_signal() => return result,
        active = retried(|| client.active_checkout(&options.target)) => active?,
    };
    let publishing = std::cell::Cell::new(false);
    let (serving, polling, publishing) = (&options, &client, &publishing);
    let waiting = |generation: i64| async move {
        tokio::select! {
            result = shutdown_signal() => Err(result),
            result = location_heartbeats(|| report_location_health(serving, bearer, session_id, sqlbuild_orchestration::platform::models::LocationHealth::Heartbeat {})) => Err(result),
            next = next_upload(serving, script, polling, (generation, publishing)) => Ok(next),
        }
    };
    let mut active = match active {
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
                    match compile(&options, script, &checkout, record.generation).await {
                        Ok((pinned, _)) => pinned,
                        Err(error) => {
                            drop(write_output(&[(
                                Stream::Stderr,
                                &format!(
                                    "Checkout {} can't be served: {}. Retrying in 30 seconds or on the next upload.\n",
                                    record.snapshot_id,
                                    redact_error_text(&error.to_string())
                                ),
                            )]));
                            let upload = waiting(record.generation + 1);
                            tokio::pin!(upload);
                            loop {
                                let prepared = async {
                                    tokio::time::sleep(
                                        crate::native_commands::constants::CHECKOUT_PREPARE_RETRY,
                                    )
                                    .await;
                                    compile(&options, script, &checkout, record.generation).await
                                };
                                tokio::select! {
                                    waited = &mut upload => break match waited {
                                        Ok(next) => next?,
                                        Err(result) => return result,
                                    },
                                    prepared = prepared => {
                                        if let Ok((pinned, _)) = prepared {
                                            drop(write_output(&[(
                                                Stream::Stderr,
                                                &format!(
                                                    "Prepared checkout {} again.\n",
                                                    record.snapshot_id
                                                ),
                                            )]));
                                            if !publishing.get() {
                                                break pinned;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                None => {
                    let mut pinned = pin(&options, script, record.generation, None).await?;
                    if let Some(active) = pinned.checkout.as_mut() {
                        active.locations = locations;
                        active.calendar_snapshot = Some(record.snapshot_id);
                    }
                    pinned
                }
            }
        }
        None => match waiting(1).await {
            Ok(first) => first?,
            Err(result) => return result,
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
            next = next_upload(&options, script, &client, (generation, publishing)) => next?,
        };
    }
}

/// `read`'s answer, asked again each second while the server is unreachable or answers with a failure a retry can fix.
async fn retried<T, F: Future<Output = Result<T, ClientError>>>(
    read: impl Fn() -> F,
) -> Result<T, ControlError> {
    let mut reported = false;
    loop {
        match read().await {
            Ok(answer) => return Ok(answer),
            Err(error) if error.retryable() => {
                if !std::mem::replace(&mut reported, true) {
                    drop(write_output(&[(
                        Stream::Stderr,
                        &format!(
                            "Waiting for the control server: {}\n",
                            redact_error_text(&error.to_string())
                        ),
                    )]));
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            Err(error) => return Err(ControlError::Invalid(error.to_string())),
        }
    }
}
