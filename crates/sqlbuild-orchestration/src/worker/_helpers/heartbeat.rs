//! A dedicated native runtime keeps heartbeat IO independent of warehouse work and Python's GIL.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::runs::models::RunExecution;
use crate::worker::_helpers::session::observe;
use crate::worker::errors::WorkerError;
use crate::worker::models::{WorkerClient, WorkerSession};
use crate::worker::types::LostContact;
use dagnet_server::run_process::main::start_heartbeat::start_heartbeat;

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
    let lost_contact = Arc::new(LostContact::new());
    let (stop, thread, started) = {
        let cancelled = Arc::clone(&cancelled);
        let waiting = Arc::clone(&waiting_nodes);
        let known = Arc::clone(&takeovers);
        start_heartbeat::<_, WorkerError>(
            (client.0, "sqb-worker-heartbeat"),
            (
                Arc::clone(&cancelled),
                Arc::clone(&control_lost),
                Arc::clone(&lost_contact),
            ),
            grace,
            move |heartbeat| observe((&cancelled, &waiting, &known), heartbeat),
        )?
    };
    let session = WorkerSession {
        execution,
        cancel_requested: cancelled,
        waiting_nodes,
        takeovers,
        control_lost,
        lost_contact,
        grace,
        stop,
        thread: Some(thread),
    };
    started
        .await
        .map_err(|_| WorkerError::Configuration("heartbeat thread stopped during startup"))??;
    Ok(session)
}
