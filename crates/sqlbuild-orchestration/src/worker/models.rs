//! A worker owns only an API credential, never a control-store connection.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::lost_runs::models::Takeover;
use crate::runs::models::RunExecution;
use crate::worker::types::{KnownTakeovers, WaitingNodes};

#[derive(Clone, Debug)]
pub struct WorkerClient(pub(crate) dagnet_server::worker::models::WorkerConnection);

/// Keep this owner alive through execution and terminal reporting, then stop and join its heartbeat.
#[derive(Debug)]
pub struct WorkerSession {
    pub execution: RunExecution,
    pub(crate) cancel_requested: Arc<AtomicBool>,
    /// The nodes other runs still held at the latest heartbeat.
    pub(crate) waiting_nodes: Arc<WaitingNodes>,
    /// The ended runs whose statements may still write nodes the run holds, by run, from its execution and heartbeats.
    pub(crate) takeovers: Arc<KnownTakeovers>,
    /// Set once no heartbeat has reached the server for the grace period; the session is then also cancelled.
    pub(crate) control_lost: Arc<AtomicBool>,
    /// When the server last heard from the worker, once control is lost.
    pub(crate) lost_contact: Arc<crate::worker::types::LostContact>,
    /// How long the worker keeps going without its server.
    pub grace: std::time::Duration,
    pub(crate) stop: tokio::sync::watch::Sender<bool>,
    pub(crate) thread: Option<std::thread::JoinHandle<()>>,
}

/// The signal the server sent a run's worker to stop it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkerSignal {
    /// SIGTERM, or a container's stop: the worker cancels its running statements and reports the run cancelled.
    Terminate,
    /// SIGKILL: the worker stops at once.
    Kill,
}

/// How the server stopped a run's worker: when it asked it to stop, the grace it gave, when it killed it, and the exit code it ended the run with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WorkerStop {
    /// The newest SIGTERM; null when the server only killed the worker.
    pub sigterm_at: Option<DateTime<Utc>>,
    /// How long the server waits after SIGTERM before SIGKILL, at least; a Python step stopping can extend it up to the server's `max_cancel_grace`.
    pub grace_seconds: u32,
    pub sigkill_at: Option<DateTime<Utc>>,
    /// The worker's exit code when the server ended the run after it exited; null when the worker reported the end itself.
    pub exit_code: Option<i64>,
}

/// What a worker's heartbeat learns: whether to stop, and which nodes other runs still hold.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HeartbeatResponse {
    pub cancel_requested: bool,
    /// The run writes each of these once a later heartbeat no longer lists it.
    #[serde(default)]
    pub waiting_nodes: BTreeSet<String>,
    /// Ended runs whose statements may still write nodes another run handed this one, which it hasn't started; it stops each before writing them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takeovers: Vec<Takeover>,
}
