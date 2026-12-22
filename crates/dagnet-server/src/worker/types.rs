use uuid::Uuid;
/// A host's decoded execution must match the claim the supervisor launched.
pub trait Execution: serde::de::DeserializeOwned {
    fn identity(&self) -> (Uuid, Uuid);
}

use std::sync::{Arc, OnceLock, atomic::AtomicBool};
pub type HeartbeatSignals = (
    Arc<AtomicBool>,
    Arc<AtomicBool>,
    Arc<OnceLock<std::time::Instant>>,
);
pub type HeartbeatThread<E> = (
    tokio::sync::watch::Sender<bool>,
    std::thread::JoinHandle<()>,
    tokio::sync::oneshot::Receiver<Result<(), E>>,
);
