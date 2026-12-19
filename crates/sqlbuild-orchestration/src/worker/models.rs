//! A worker owns only an API credential, never a control-store connection.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::models::ControlClient;
use crate::lost_runs::models::Takeover;
use crate::runs::models::{RunExecution, RunStatus};
use crate::worker::types::{KnownTakeovers, WaitingNodes};

#[derive(Clone, Debug)]
pub struct WorkerClient {
    pub(crate) connection: ControlClient,
    pub(crate) run_url: reqwest::Url,
    pub(crate) run_id: Uuid,
    pub(crate) claim_id: Uuid,
}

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

/// A run's lifecycle changes, in the order the build made them, and the thread that sends them in batches; build threads never wait for the server unless it is full.
#[derive(Debug)]
pub struct RunOutbox {
    pub(crate) shared: Arc<OutboxShared>,
    pub(crate) sender: Option<std::thread::JoinHandle<()>>,
}

#[derive(Debug, Default)]
pub(crate) struct OutboxShared {
    pub(crate) state: Mutex<OutboxState>,
    pub(crate) wake: std::sync::Condvar,
}

#[derive(Debug, Default)]
pub(crate) struct OutboxState {
    /// Unacknowledged changes, oldest first; the sender's batch is a prefix of them.
    pub(crate) queued: std::collections::VecDeque<crate::runs::models::RunChangeRequest>,
    /// When the oldest queued change arrived.
    pub(crate) oldest: Option<std::time::Instant>,
    /// Someone waits for the queue to drain, so the sender doesn't wait for a fuller batch.
    pub(crate) flushing: bool,
    pub(crate) closing: bool,
    /// Why sending stopped; every later change and drain fails with it.
    pub(crate) failure: Option<String>,
    /// The server refused a batch for a reason other than this worker's claim, so it still takes the run's single reports, such as its last one.
    pub(crate) answering: bool,
    /// How many changes were ever queued, and how many of those the server has acknowledged.
    pub(crate) pushed: u64,
    pub(crate) acknowledged: u64,
    /// Build threads waiting for their change to be acknowledged, so the sender doesn't wait for a fuller batch.
    pub(crate) confirming: usize,
    /// The latest batch failed and is being retried through an outage, so nobody waits for an acknowledgement.
    pub(crate) waiting_out: bool,
    /// What was queued under each event ID, so one ID is never sent with two contents.
    pub(crate) emitted: std::collections::HashMap<Uuid, EmittedChange>,
}

/// A change queued under one event ID: its position among every change ever queued, and a digest of its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EmittedChange {
    pub(crate) position: u64,
    pub(crate) digest: u64,
}

/// How a change enters the queue: a new event ID, the same content again, or other content under an ID already queued.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    New,
    Duplicate { position: u64 },
    Conflict { position: u64, content: String },
}

/// Why a worker gave up a request: the server refused it, or stayed unreachable past the grace period.
#[derive(Debug)]
pub(crate) enum Unsent {
    Refused(crate::api::errors::ClientError),
    Outage {
        grace: std::time::Duration,
        error: crate::api::errors::ClientError,
    },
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

/// A physical launcher uses the database clock and current liveness, never an old run event.
#[derive(Debug, Deserialize)]
pub struct RunObservation {
    pub status: RunStatus,
    pub cancel_requested_at: Option<DateTime<Utc>>,
    /// Whether a person forced the cancel, so the worker is killed without its grace period; read from the force's event.
    #[serde(default)]
    pub force_cancel_requested: bool,
    pub claimed_at: Option<DateTime<Utc>>,
    /// When the run's newest launch was interrupted before its container started, while the run waits to start; its next launch follows it.
    #[serde(default)]
    pub launch_interrupted_at: Option<DateTime<Utc>>,
    pub last_heartbeat_at: Option<DateTime<Utc>>,
    pub observed_at: DateTime<Utc>,
    /// When the last Python step its worker reported stopping reaches the end of its cancel grace; read from the steps' stopping events.
    #[serde(default)]
    pub stopping_until: Option<DateTime<Utc>>,
}
