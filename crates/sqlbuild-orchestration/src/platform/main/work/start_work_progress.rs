//! A dedicated native runtime reports progress on claimed work, so a busy compile or a blocked location loop can't make healthy work look stalled.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uuid::Uuid;

use crate::api::errors::ClientError;
use crate::platform::constants::{WORK_PROGRESS_INTERVAL, WORK_PROGRESS_REQUEST_TIMEOUT};
use crate::platform::models::{LocationWorkClient, LocationWorkProgress, WorkProgressPings};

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
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let signal = (Arc::clone(&shared_step), Arc::clone(&fenced));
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
        stop,
        thread: Some(thread),
    })
}

async fn progress_loop(
    client: LocationWorkClient,
    (request_id, claim_id, session_id): (Uuid, Uuid, Uuid),
    (step, fenced): (Arc<Mutex<String>>, Arc<AtomicBool>),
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
            Ok(Err(ClientError::Rejected(status)))
                if matches!(status.as_u16(), 401 | 403 | 404 | 405 | 409 | 410) =>
            {
                fenced.store(status == reqwest::StatusCode::CONFLICT, Ordering::Release);
                return;
            }
            _ => {}
        }
    }
}

impl WorkProgressPings {
    /// Report `step` from the next ping on.
    pub fn set_step(&self, step: &str) {
        let mut current = self
            .step
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        step.clone_into(&mut current);
    }

    /// Whether the server refused a ping because the claim ended or the work stalled.
    pub fn fenced(&self) -> bool {
        self.fenced.load(Ordering::Acquire)
    }
}

impl Drop for WorkProgressPings {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
