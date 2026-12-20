//! A worker's outbox of ordered changes, its grace period, and why it gave up a request.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use dagnet_api::api::errors::ClientError;

/// How long a worker keeps going while its control server is unreachable, and the setting that chose it, which messages name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grace {
    pub period: Duration,
    pub variable: &'static str,
}

/// A run's changes, in the order the build made them, and the thread that sends them in batches; build threads never wait for the server unless it is full.
#[derive(Debug)]
pub struct Outbox<C> {
    pub(crate) shared: Arc<OutboxShared<C>>,
    pub(crate) sender: Option<std::thread::JoinHandle<()>>,
}

#[derive(Debug)]
pub struct OutboxShared<C> {
    pub(crate) state: Mutex<OutboxState<C>>,
    pub(crate) wake: Condvar,
}

impl<C> Default for OutboxShared<C> {
    fn default() -> Self {
        Self {
            state: Mutex::new(OutboxState::default()),
            wake: Condvar::new(),
        }
    }
}

#[derive(Debug)]
pub struct OutboxState<C> {
    /// Unacknowledged changes, oldest first; the sender's batch is a prefix of them.
    pub(crate) queued: VecDeque<C>,
    /// When the oldest queued change arrived.
    pub(crate) oldest: Option<Instant>,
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
    pub(crate) emitted: HashMap<Uuid, EmittedChange>,
}

impl<C> Default for OutboxState<C> {
    fn default() -> Self {
        Self {
            queued: VecDeque::new(),
            oldest: None,
            flushing: false,
            closing: false,
            failure: None,
            answering: false,
            pushed: 0,
            acknowledged: 0,
            confirming: 0,
            waiting_out: false,
            emitted: HashMap::new(),
        }
    }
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
pub enum Unsent {
    Refused(ClientError),
    Outage { grace: Grace, error: ClientError },
}
