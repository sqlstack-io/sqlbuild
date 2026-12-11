//! One process's writers to a control store take turns in arrival order before they take a connection: a SQLite store's instead of SQLite's busy backoff, and a PostgreSQL database's instead of each holding a pooled connection while it waits for the writer lock.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::store::constants::STATEMENT_TIMEOUT;
use crate::store::errors::ControlError;
use crate::store::models::WriterTurn;

/// How long a writer waits for its turn; the same bound SQLite's busy handler gives it.
const WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The store a gate serializes: a SQLite file, or a PostgreSQL database, whose writer lock is database-wide.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum GateKey {
    Sqlite(PathBuf),
    Postgres(String),
}

/// One store's turn and when its current writer took it; the time lives only as long as the turn.
#[derive(Clone, Default)]
struct Gate {
    turn: Arc<tokio::sync::Mutex<()>>,
    taken: Arc<Mutex<Weak<Instant>>>,
}

/// Wait for this process's turn to write `path`; the turn ends when it drops.
pub(crate) async fn writer_turn(path: &Path) -> Result<WriterTurn, ControlError> {
    let gate: Gate = gate(GateKey::Sqlite(path.canonicalize()?));
    taken(gate, WRITER_WAIT).await.ok_or_else(|| {
        ControlError::Sqlite(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("another writer in this process held the control store".into()),
        ))
    })
}

/// Wait for this process's turn to write `pool`'s database (its user's database when unnamed), as long as a statement may wait for the writer lock; the turn ends when it drops.
pub(crate) async fn postgres_writer_turn(
    pool: &sqlx_postgres::PgPool,
) -> Result<WriterTurn, ControlError> {
    let options = pool.connect_options();
    let database: String = format!(
        "{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or(options.get_username())
    );
    taken(gate(GateKey::Postgres(database)), STATEMENT_TIMEOUT)
        .await
        .ok_or(ControlError::WriterTurnTimedOut(STATEMENT_TIMEOUT))
}

/// `gate`'s turn once the writers before it have had theirs, or `None` after `wait`.
async fn taken(gate: Gate, wait: Duration) -> Option<WriterTurn> {
    let turn = match tokio::time::timeout(wait, gate.turn.lock_owned()).await {
        Ok(turn) => turn,
        Err(tokio::time::error::Elapsed { .. }) => return None,
    };
    let taken: Arc<Instant> = Arc::new(Instant::now());
    *gate
        .taken
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::downgrade(&taken);
    Some(WriterTurn {
        _turn: turn,
        _taken: taken,
    })
}

/// How long this process's current writer of `path` has held its turn; zero while no writer has it.
pub(crate) fn writer_held_for(path: &Path) -> Result<Duration, ControlError> {
    let gate: Option<Gate> = gates().get(&GateKey::Sqlite(path.canonicalize()?)).cloned();
    let taken: Option<Arc<Instant>> = gate.and_then(|gate| {
        gate.taken
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .upgrade()
    });
    Ok(taken.map_or(Duration::ZERO, |taken| taken.elapsed()))
}

fn gate(key: GateKey) -> Gate {
    gates().entry(key).or_default().clone()
}

fn gates() -> MutexGuard<'static, HashMap<GateKey, Gate>> {
    static GATES: OnceLock<Mutex<HashMap<GateKey, Gate>>> = OnceLock::new();
    GATES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
