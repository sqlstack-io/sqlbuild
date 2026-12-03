//! Native database handles and bound values shared by control-plane operations.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlbuild_recall::schema::models::ColumnType;
use sqlbuild_recall::store::models::ConflictEvidence;
use tokio::sync::broadcast;
use uuid::Uuid;

/// An installation's control store. Workers and locations never receive this handle.
#[derive(Clone, Debug)]
pub enum ControlStore {
    Sqlite(SqliteStore),
    Postgres(sqlx_postgres::PgPool),
}

/// A SQLite store's file, and an idle connection that keeps its WAL index between transactions.
#[derive(Clone, Debug)]
pub struct SqliteStore {
    pub(crate) path: PathBuf,
    pub(crate) _keeper: Arc<Mutex<rusqlite::Connection>>,
}

impl std::ops::Deref for SqliteStore {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for SqliteStore {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// The first copy wins; duplicate events retain their original storage cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecallAppendOutcome {
    pub inserted: bool,
    pub storage_id: Option<i64>,
    pub conflict: Option<ConflictEvidence>,
}

/// A control-plane fact shares Recall's durable sequencing and conflict handling.
#[derive(Debug)]
pub(crate) struct ControlEvent<'a> {
    pub(crate) event_id: Uuid,
    pub(crate) invocation_id: String,
    pub(crate) event_type: &'a str,
    pub(crate) producer: &'static str,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) run_id: Option<Uuid>,
    pub(crate) payload: serde_json::Value,
}

/// A row whose location and target decide whether a person's target-scoped read may name it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TargetRow {
    Run(Uuid),
    Trigger(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransactionMode {
    Read,
    Write,
    /// A write with SQLite foreign keys off, so a migration can rebuild a referenced table; it checks them before commit.
    Migrate,
    /// A write that may run long, as publishing a large snapshot does: PostgreSQL holds it to the long statement and idle limits.
    Publish,
}

/// An owned transaction; abandoning it rolls back, including when an async task is cancelled.
#[derive(Debug)]
pub(crate) struct ControlTransaction {
    pub(crate) connection: Option<Connection>,
    /// The store it began on, for reads that run in their own short transactions, such as a whole snapshot's nodes.
    pub(crate) store: ControlStore,
    pub(crate) now: DateTime<Utc>,
    /// How it began: a read transaction never writes, and takes no turn on the writer gate.
    pub(crate) mode: TransactionMode,
    pub(crate) changes: BTreeSet<Change>,
    pub(crate) notifications: Option<broadcast::Sender<ChangeMessage>>,
    /// This process's turn to write a SQLite store, held until the transaction ends.
    pub(crate) _writer: Option<WriterTurn>,
    /// When a writing transaction took the store's writer lock; `None` for a read.
    pub(crate) writer_taken: Option<std::time::Instant>,
    /// The longest writer hold it saw as it began: its own wait for the lock, or this process's current SQLite writer's turn.
    pub(crate) seen_hold: std::time::Duration,
}

/// This process's turn to write one SQLite store, and the time its gate reports the turn taken until it drops.
#[derive(Debug)]
pub(crate) struct WriterTurn {
    pub(crate) _turn: tokio::sync::OwnedMutexGuard<()>,
    pub(crate) _taken: std::sync::Arc<std::time::Instant>,
}

#[derive(Debug)]
pub(crate) enum Connection {
    Sqlite(rusqlite::Connection),
    Postgres(sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>),
}

impl ControlStore {
    /// A PostgreSQL store's host, port, database and options (such as its schema), or a SQLite store's file.
    pub(crate) fn identity(&self) -> String {
        match self {
            ControlStore::Postgres(pool) => {
                let options = pool.connect_options();
                format!(
                    "{}:{}/{}?{}",
                    options.get_host(),
                    options.get_port(),
                    options.get_database().unwrap_or_default(),
                    options.get_options().unwrap_or_default()
                )
            }
            ControlStore::Sqlite(sqlite) => sqlite.path.display().to_string(),
        }
    }
}

impl ControlTransaction {
    /// Whether the store is PostgreSQL, for the few reads written differently there.
    pub(crate) fn is_postgres(&self) -> bool {
        matches!(self.connection, Some(Connection::Postgres(_)))
    }

    /// `column`, a compressed body, selected as hexadecimal text, never as bytes, which the store returns one JSON number per byte.
    pub(crate) fn hex_column(&self, column: &str) -> String {
        if self.is_postgres() {
            format!("encode({column}, 'hex')")
        } else {
            format!("hex({column})")
        }
    }
}

/// Transaction-local invalidations, not another durable lifecycle or event log.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// Parameters keep their PostgreSQL types; SQLite uses their corresponding storage classes.
#[derive(Clone, Debug)]
pub(crate) enum Parameter {
    Null(ColumnType),
    Text(String),
    OptionalText(Option<String>),
    Bytes(Vec<u8>),
    Integer(i64),
    Real(f64),
    Json(serde_json::Value),
    Boolean(bool),
    Id(Uuid),
    OptionalId(Option<Uuid>),
    Time(DateTime<Utc>),
    OptionalTime(Option<DateTime<Utc>>),
}

impl Parameter {
    /// Numbered placeholders for the parameters at these positions, such as an IN list.
    pub(crate) fn placeholders(positions: std::ops::RangeInclusive<usize>) -> String {
        positions
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}
