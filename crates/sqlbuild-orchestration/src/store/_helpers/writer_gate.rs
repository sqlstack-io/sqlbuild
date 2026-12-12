//! One process's writers to a control store take turns in arrival order before they take a connection: a SQLite store's instead of SQLite's busy backoff, and a PostgreSQL database's instead of each holding a pooled connection while it waits for the writer lock. An urgent writer, such as a lease renewal, a worker heartbeat or a person's retry or cancel, waits behind at most the writer holding the turn and one ordinary writer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::health::main::note_request::note_request;
use crate::store::constants::STATEMENT_TIMEOUT;
use crate::store::errors::ControlError;
use crate::store::models::{ControlStore, WriterHolder, WriterTurn};

/// How long a writer waits for its turn; the same bound SQLite's busy handler gives it.
const WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The store a gate serializes: a SQLite file, or a PostgreSQL database, whose writer lock is database-wide.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum GateKey {
    Sqlite(PathBuf),
    Postgres(String),
}

/// One store's turn and who holds it since when; the holder lives only as long as the turn. Ordinary writers queue for `queue` before they queue for the turn, so only one of them waits for the turn at a time, and an urgent writer, which queues for the turn directly, goes ahead of the rest.
#[derive(Clone, Default)]
struct Gate {
    turn: Arc<tokio::sync::Mutex<()>>,
    queue: Arc<tokio::sync::Mutex<()>>,
    holder: Arc<Mutex<Weak<WriterHolder>>>,
}

tokio::task_local! {
    /// Set while the current task's writes are urgent.
    static URGENT: ();
}

/// `work`, whose writes take this process's writer turn ahead of queued ordinary writers.
pub(crate) async fn urgent<F: std::future::Future>(work: F) -> F::Output {
    URGENT.scope((), work).await
}

/// Wait for this process's turn to write `path`; the turn ends when it drops.
pub(crate) async fn writer_turn(path: &Path) -> Result<WriterTurn, ControlError> {
    let gate: Gate = gate(GateKey::Sqlite(path.canonicalize()?));
    taken(gate, WRITER_WAIT).await.map_err(|holder| {
        ControlError::Sqlite(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some(format!(
                "another writer in this process held the control store{}",
                holding_writer(holder.as_ref())
            )),
        ))
    })
}

/// Wait for this process's turn to write `pool`'s database (its user's database when unnamed), as long as a statement may wait for the writer lock; the turn ends when it drops.
pub(crate) async fn postgres_writer_turn(
    pool: &sqlx_postgres::PgPool,
) -> Result<WriterTurn, ControlError> {
    taken(gate(postgres_key(pool)), STATEMENT_TIMEOUT)
        .await
        .map_err(|holder| {
            ControlError::WriterTurnTimedOut(STATEMENT_TIMEOUT, holding_writer(holder.as_ref()))
        })
}

/// The gate key of `pool`'s database, its user's database when unnamed.
fn postgres_key(pool: &sqlx_postgres::PgPool) -> GateKey {
    let options = pool.connect_options();
    GateKey::Postgres(format!(
        "{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or(options.get_username())
    ))
}

/// `gate`'s turn once the writers before it have had theirs, or for an urgent writer once the writer holding it and the one ordinary writer next in line have had theirs, held for the operation the current task serves; after `wait`, the writer that still held it, if any. The wait counts toward the current request's writer turns.
async fn taken(gate: Gate, wait: Duration) -> Result<WriterTurn, Option<Arc<WriterHolder>>> {
    let waiting = Instant::now();
    let urgent: bool = URGENT.try_with(|()| ()).is_ok();
    let queued = async {
        let line = if urgent {
            None
        } else {
            Some(Arc::clone(&gate.queue).lock_owned().await)
        };
        let turn = Arc::clone(&gate.turn).lock_owned().await;
        drop(line);
        turn
    };
    let taken = tokio::time::timeout(wait, queued).await;
    let waited: Duration = waiting.elapsed();
    note_request(|timings| timings.note_writer_wait(waited));
    let turn = match taken {
        Ok(turn) => turn,
        Err(tokio::time::error::Elapsed { .. }) => return Err(current(&gate)),
    };
    let mut route: Option<String> = None;
    note_request(|timings| {
        route.clone_from(
            &timings
                .route
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    });
    let holder: Arc<WriterHolder> = Arc::new(WriterHolder {
        operation: route.unwrap_or_else(|| "background work".to_owned()),
        taken: Instant::now(),
        locked: std::sync::OnceLock::new(),
    });
    *gate
        .holder
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::downgrade(&holder);
    Ok(WriterTurn {
        _turn: turn,
        holder,
    })
}

/// How long this process's current writer of `path` has held its turn; zero while no writer has it.
pub(crate) fn writer_held_for(path: &Path) -> Result<Duration, ControlError> {
    let gate: Option<Gate> = gates().get(&GateKey::Sqlite(path.canonicalize()?)).cloned();
    Ok(gate
        .and_then(|gate| current(&gate))
        .map_or(Duration::ZERO, |holder| holder.taken.elapsed()))
}

/// The operation in this process holding `store`'s writer lock, and for how long; `None` while no writer here has it, including while the writer with the turn still waits for another process's lock.
pub(crate) fn current_writer(
    store: &ControlStore,
) -> Result<Option<(String, Duration)>, ControlError> {
    let key: GateKey = match store {
        ControlStore::Sqlite(path) => GateKey::Sqlite(path.canonicalize()?),
        ControlStore::Postgres(pool) => postgres_key(pool),
    };
    let gate: Option<Gate> = gates().get(&key).cloned();
    Ok(gate.and_then(|gate| current(&gate)).and_then(|holder| {
        let locked: Instant = *holder.locked.get()?;
        Some((holder.operation.clone(), locked.elapsed()))
    }))
}

/// The writer holding `gate`'s turn now.
fn current(gate: &Gate) -> Option<Arc<WriterHolder>> {
    gate.holder
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .upgrade()
}

/// `; <operation> held it for N s`, naming the writer that held the turn, or nothing when none did.
fn holding_writer(holder: Option<&Arc<WriterHolder>>) -> String {
    holder.map_or_else(String::new, |holder| {
        format!(
            "; {} held it for {} s",
            holder.operation,
            holder.taken.elapsed().as_secs()
        )
    })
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
