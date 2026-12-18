//! A dedicated native runtime reports progress on claimed work, so a busy compile or a blocked location loop can't make healthy work look stalled.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uuid::Uuid;

use crate::platform::constants::{WORK_PROGRESS_INTERVAL, WORK_PROGRESS_REQUEST_TIMEOUT};
use crate::platform::models::{LocationWorkClient, LocationWorkProgress, WorkProgressPings};
use dagnet_api::api::errors::ClientError;

/// Report `step` on the claimed `request_id` now and every interval, until the returned pings drop or the server refuses them.
pub fn start_work_progress(
    client: &LocationWorkClient,
    (request_id, claim_id, session_id): (Uuid, Uuid, Uuid),
    step: &str,
) -> Result<WorkProgressPings, ClientError> {
    let client = LocationWorkClient {
        connection: client.connection.independent()?,
        ..client.clone()
    };
    let shared_step = Arc::new(Mutex::new(step.to_owned()));
    let fenced = Arc::new(AtomicBool::new(false));
    let stop_marker = std::env::temp_dir().join(format!("sqb-work-stop-{request_id}"));
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let signal = (
        Arc::clone(&shared_step),
        Arc::clone(&fenced),
        stop_marker.clone(),
    );
    let thread = std::thread::Builder::new()
        .name("sqb-work-progress".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(progress_loop(
                client,
                (request_id, claim_id, session_id),
                signal,
                stopping,
            ));
            runtime.shutdown_timeout(Duration::from_secs(1));
        })
        .map_err(|_| ClientError::Configuration("work progress thread did not start"))?;
    Ok(WorkProgressPings {
        step: shared_step,
        fenced,
        stop_marker,
        stop,
        thread: Some(thread),
    })
}

async fn progress_loop(
    client: LocationWorkClient,
    (request_id, claim_id, session_id): (Uuid, Uuid, Uuid),
    (step, fenced, stop_marker): (Arc<Mutex<String>>, Arc<AtomicBool>, std::path::PathBuf),
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(WORK_PROGRESS_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return,
            _ = interval.tick() => {}
        }
        let progress = LocationWorkProgress {
            claim_id,
            session_id,
            step: step.lock().map_or_else(
                |poisoned| poisoned.into_inner().clone(),
                |step| step.clone(),
            ),
        };
        let result = tokio::select! {
            biased;
            _ = stop.changed() => return,
            result = tokio::time::timeout(
                WORK_PROGRESS_REQUEST_TIMEOUT,
                client.progress(request_id, &progress),
            ) => result,
        };
        match result {
            Ok(Ok(false)) => return,
            Ok(Err(error))
                if error.status().is_some_and(|status| {
                    matches!(status.as_u16(), 401 | 403 | 404 | 405 | 409 | 410)
                }) =>
            {
                let conflict = error.status() == Some(reqwest::StatusCode::CONFLICT);
                fenced.store(conflict, Ordering::Release);
                if conflict {
                    let _ = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&stop_marker);
                }
                return;
            }
            _ => {}
        }
    }
}
