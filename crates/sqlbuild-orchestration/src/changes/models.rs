//! SQLBuild's changes: what a transaction changed, and the topics its subscribers hear about.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use dagnet_store::store::models::ChangeKey;
use dagnet_store::store::types::AfterCommit;

/// Transaction-local invalidations, not another durable lifecycle or event log.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    /// The run itself changed: queued, claimed, started, ended, cancelled, retried or acknowledged.
    Run(Uuid),
    /// Work inside the run moved on, such as a node finishing; run listings never hear of it.
    RunProgress(Uuid),
    Trigger(Uuid),
    Snapshot(Uuid, String),
    NodeStatus(Uuid, String),
    /// A condition was acknowledged or withdrawn; the Overview reloads on the runs topic.
    Attention(Uuid, String),
    /// A location target checked in or reported health other than a warehouse sync, such as a load or connection check.
    LocationHealth(Uuid, String),
    /// A location target reported how its warehouse sync is going.
    WarehouseSync(Uuid, String),
    /// Work was queued for a location target, such as a person's plan.
    LocationWork(Uuid, String),
    Credentials,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChangeTopic {
    Runs,
    Run(Uuid),
    Ticks,
    Snapshot,
    NodeStatus,
    /// Only people's feeds carry it, so the pages they watch reload; a location knows its own health.
    LocationHealth,
    /// Only people's feeds carry it, like `LocationHealth`.
    WarehouseSync,
    /// Only locations' feeds carry it, so a location claims new work without waiting for its next poll.
    LocationWork,
}

/// Fixed-size routing payloads fit PostgreSQL NOTIFY even with long target labels.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChangeMessage {
    Changed {
        location_id: Uuid,
        target_hash: String,
        topic: ChangeTopic,
    },
    CredentialsChanged,
    Resync,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ChangedScope {
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
}

impl From<Change> for ChangeKey {
    fn from(change: Change) -> Self {
        Self(serde_json::to_string(&change).unwrap_or_default())
    }
}

/// The messages a committed SQLite transaction sends to this process's subscribers of its file.
#[derive(Debug)]
pub(crate) struct SqliteDelivery {
    pub(crate) sender: tokio::sync::broadcast::Sender<ChangeMessage>,
    pub(crate) messages: std::collections::BTreeSet<ChangeMessage>,
}

impl AfterCommit for SqliteDelivery {
    fn deliver(self: Box<Self>) {
        for message in self.messages {
            let _ = self.sender.send(message);
        }
    }
}
