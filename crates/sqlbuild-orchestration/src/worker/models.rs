//! A worker owns only an API credential, never a control-store connection.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::runs::models::{RunExecution, RunStatus};
use crate::worker::types::{KnownTakeovers, WaitingNodes};
use dagnet_api::api::models::ControlClient;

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
