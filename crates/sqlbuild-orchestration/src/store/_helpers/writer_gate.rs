//! One process's writers to a SQLite store take turns in arrival order, not SQLite's busy backoff.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::store::errors::ControlError;
use crate::store::models::WriterTurn;

/// How long a writer waits for its turn; the same bound SQLite's busy handler gives it.
const WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// One store's turn and when its current writer took it; the time lives only as long as the turn.
#[derive(Clone, Default)]
struct Gate {
    turn: Arc<tokio::sync::Mutex<()>>,
    taken: Arc<Mutex<Weak<Instant>>>,
}

/// Wait for this process's turn to write `path`; the turn ends when it drops.
pub(crate) async fn writer_turn(path: &Path) -> Result<WriterTurn, ControlError> {
    let gate: Gate = gates().entry(path.canonicalize()?).or_default().clone();
    let turn = tokio::time::timeout(WRITER_WAIT, gate.turn.lock_owned())
        .await
        .map_err(|_| {
            ControlError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                Some("another writer in this process held the control store".into()),
            ))
        })?;
    let taken: Arc<Instant> = Arc::new(Instant::now());
    *gate
        .taken
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::downgrade(&taken);
    Ok(WriterTurn {
        _turn: turn,
        _taken: taken,
    })
}

/// How long this process's current writer of `path` has held its turn; zero while no writer has it.
pub(crate) fn writer_held_for(path: &Path) -> Result<Duration, ControlError> {
    let gate: Option<Gate> = gates().get(&path.canonicalize()?).cloned();
    let taken: Option<Arc<Instant>> = gate.and_then(|gate| {
        gate.taken
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .upgrade()
    });
    Ok(taken.map_or(Duration::ZERO, |taken| taken.elapsed()))
}

fn gates() -> MutexGuard<'static, HashMap<PathBuf, Gate>> {
    static GATES: OnceLock<Mutex<HashMap<PathBuf, Gate>>> = OnceLock::new();
    GATES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
