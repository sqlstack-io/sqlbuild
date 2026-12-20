//! What a worker session shares with its heartbeat thread.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::lost_runs::models::Takeover;
use crate::runs::models::RunChangeRequest;

/// The nodes other runs still hold, which only ever shrinks.
pub type WaitingNodes = Mutex<BTreeSet<String>>;

/// Each lost run whose statements may still write nodes this run holds, by run ID.
pub type KnownTakeovers = Mutex<BTreeMap<Uuid, Takeover>>;

/// When the server last heard from a worker that lost it, set once control is lost.
pub type LostContact = std::sync::OnceLock<std::time::Instant>;

/// What the session shares with its heartbeat thread: whether it is cancelled, its waits and takeovers, and whether control is lost and when the server last heard from it.
pub type SessionSignals = (
    Arc<AtomicBool>,
    (Arc<WaitingNodes>, Arc<KnownTakeovers>),
    (Arc<AtomicBool>, Arc<LostContact>),
);

/// A run's outbox of lifecycle changes.
pub type RunOutbox = dagnet_worker::worker::models::Outbox<RunChangeRequest>;
