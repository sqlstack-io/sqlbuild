//! A dedicated native runtime keeps heartbeat IO independent of warehouse work and Python's GIL.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::runs::models::{RunExecution, Takeover};
use crate::worker::_helpers::session::observe;
use crate::worker::constants::HEARTBEAT_INTERVAL;
use crate::worker::errors::WorkerError;
use crate::worker::models::{WorkerClient, WorkerSession};

/// Heartbeat every interval. Once none has reached the server for `grace`, mark control lost and cancel the session, so the build cancels its statements and starts nothing more before the server's silence limit.
async fn heartbeat_loop(
    client: WorkerClient,
    (cancelled, (waiting, takeovers), lost): (
        Arc<AtomicBool>,
        (
            Arc<Mutex<BTreeSet<String>>>,
            Arc<Mutex<BTreeMap<Uuid, Takeover>>>,
        ),
        Arc<AtomicBool>,
    ),
    (mut stop, grace): (tokio::sync::watch::Receiver<bool>, Duration),
) {
    let mut interval = tokio::time::interval(HEARTBEAT_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut contact = Instant::now();
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return,
            _ = interval.tick() => {}
        }
        let result = tokio::select! {
            biased;
            _ = stop.changed() => return,
            result = client.heartbeat() => result,
        };
        match result {
            Ok(heartbeat) => {
                contact = Instant::now();
                observe((&cancelled, &waiting, &takeovers), heartbeat);
            }
            Err(WorkerError::Rejected(status))
                if matches!(status.as_u16(), 401 | 403 | 404 | 410) =>
            {
                cancelled.store(true, Ordering::Release);
                return;
            }
            Err(_) if contact.elapsed() >= grace => {
                if !cancelled.swap(true, Ordering::AcqRel) {
                    lost.store(true, Ordering::Release);
                }
                return;
            }
            Err(_) => {}
        }
    }
}

pub(crate) async fn start_session(
    client: WorkerClient,
    (execution, grace): (RunExecution, Duration),
) -> Result<WorkerSession, WorkerError> {
    let cancelled = Arc::new(AtomicBool::new(false));
    let waiting_nodes = Arc::new(Mutex::new(execution.waiting_nodes.clone()));
    let takeovers = Arc::new(Mutex::new(
        execution
            .takeovers
            .iter()
            .map(|takeover| (takeover.run_id, takeover.clone()))
            .collect(),
    ));
    let control_lost = Arc::new(AtomicBool::new(false));
    let signal = (
        Arc::clone(&cancelled),
        (Arc::clone(&waiting_nodes), Arc::clone(&takeovers)),
        Arc::clone(&control_lost),
    );
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let (ready, started) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("sqb-worker-heartbeat".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready.send(Err(WorkerError::from(error)));
                    return;
                }
            };
            runtime.block_on(async move {
                let heartbeat = match client.connection.independent() {
                    Ok(connection) => WorkerClient {
                        connection,
                        ..client
                    },
                    Err(error) => {
                        let _ = ready.send(Err(WorkerError::from(error)));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                heartbeat_loop(heartbeat, signal, (stopping, grace)).await;
            });
            runtime.shutdown_timeout(Duration::from_secs(1));
        })?;
    let session = WorkerSession {
        execution,
        cancel_requested: cancelled,
        waiting_nodes,
        takeovers,
        control_lost,
        grace,
        stop,
        thread: Some(thread),
    };
    started
        .await
        .map_err(|_| WorkerError::Configuration("heartbeat thread stopped during startup"))??;
    Ok(session)
}
