//! The notes the control store keeps for the server's health.

use std::sync::Mutex;

use chrono::{DateTime, Utc};

/// A server session PostgreSQL cut off: a statement that ran past its limit, or a transaction left idle past its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCutOff {
    pub(crate) at: DateTime<Utc>,
    /// The transaction sat idle past its limit, rather than a statement running past its own.
    pub(crate) idle: bool,
    pub(crate) error: String,
}

/// The cut-off sessions not yet reported, oldest first, each with the database it belongs to.
#[derive(Debug)]
pub(crate) struct SessionCutOffs {
    pub(crate) pending: Mutex<Vec<(String, SessionCutOff)>>,
}

impl SessionCutOffs {
    pub(crate) const fn new() -> Self {
        Self {
            pending: Mutex::new(Vec::new()),
        }
    }
}

/// What the control store notes about the API request the current task serves.
#[derive(Debug, Default)]
pub(crate) struct StoreRequest {
    /// The route template the request matched, such as `/api/runs/{run_id}`; it names the operation a writer turn serves.
    pub(crate) route: Mutex<Option<String>>,
    /// Control store statements, and the microseconds they took.
    pub(crate) statements: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// Control store writer turns the request took, the microseconds it waited for them in all, and its longest single wait; a wait counts until the writer could start, or until it failed to.
    pub(crate) writer: (
        std::sync::atomic::AtomicU64,
        std::sync::atomic::AtomicU64,
        std::sync::atomic::AtomicU64,
    ),
}
