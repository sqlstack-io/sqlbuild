use dagnet_store::store_notes::models::StoreRequest;
use std::sync::{Arc, Mutex};
use uuid::Uuid;
/// Where one API request's time went, gathered by the code it runs while it runs.
#[derive(Debug, Default)]
pub struct RequestTimings {
    /// The person the request was authenticated as.
    pub person_id: Mutex<Option<Uuid>>,
    /// What the control store noted while serving the request: its route, statements and writer turns.
    pub store: Arc<StoreRequest>,
    /// Microseconds spent waiting for the snapshot decode budget.
    pub decode_wait_micros: std::sync::atomic::AtomicU64,
    /// Snapshot nodes decoded, and their compressed bytes.
    pub decoded: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// The first whole snapshot the request read, decoded or already cached.
    pub snapshot: Mutex<Option<Uuid>>,
}
