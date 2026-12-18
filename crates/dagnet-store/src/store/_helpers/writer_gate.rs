//! One process's writers to a control store take turns in arrival order before they take a connection: a SQLite store's instead of SQLite's busy backoff, and a PostgreSQL database's instead of each holding a pooled connection while it waits for the writer lock.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::store::constants::STATEMENT_TIMEOUT;
use crate::store::errors::ControlError;
use crate::store::models::{
    ControlStore, PostgresStore, SqliteStore, StoreHost, WriterActivity, WriterHolder, WriterTurn,
    WriterWait,
};
use crate::store_notes::main::note_store_request::note_store_request;

/// How long a writer waits for its turn; the same bound SQLite's busy handler gives it.
const WRITER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The store a gate serializes: a SQLite file, or a PostgreSQL database, whose writer lock is database-wide.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum GateKey {
    Sqlite(PathBuf),
    Postgres(String),
}

/// One store's turn, who holds it since when, and its recent waits and holds; the holder lives only as long as the turn.
#[derive(Clone, Default)]
struct Gate {
    turn: Arc<tokio::sync::Mutex<()>>,
    holder: Arc<Mutex<Weak<WriterHolder>>>,
    activity: Arc<WriterActivity>,
}

/// Wait for this process's turn to write `path`; the turn ends when it drops.
pub(crate) async fn writer_turn(sqlite: &SqliteStore) -> Result<WriterTurn, ControlError> {
    let gate: Gate = gate(GateKey::Sqlite(sqlite.path.canonicalize()?));
    taken(gate, WRITER_WAIT, sqlite.host)
        .await
        .map_err(|holder| {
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
    postgres: &PostgresStore,
) -> Result<WriterTurn, ControlError> {
    taken(
        gate(postgres_key(&postgres.pool)),
        STATEMENT_TIMEOUT,
        postgres.host,
    )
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

/// `gate`'s turn once the writers before it have had theirs, held for the operation the current task serves; after `wait`, the writer that still held it, if any.
async fn taken(
    gate: Gate,
    wait: Duration,
    host: StoreHost,
) -> Result<WriterTurn, Option<Arc<WriterHolder>>> {
    let mut route: Option<String> = None;
    note_store_request(|request| {
        route.clone_from(
            &request
                .route
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    });
    let operation: String = route.unwrap_or_else(|| "background work".to_owned());
    let waited: WriterWait = WriterWait::join(Arc::clone(&gate.activity), operation.clone());
    let turn = tokio::time::timeout(wait, Arc::clone(&gate.turn).lock_owned()).await;
    drop(waited);
    let Ok(turn) = turn else {
        return Err(current(&gate));
    };
    let holder: Arc<WriterHolder> = Arc::new(WriterHolder {
        operation,
        taken: Instant::now(),
        locked: std::sync::OnceLock::new(),
        statements: Default::default(),
        step: Default::default(),
        group: Default::default(),
        principal: Default::default(),
        activity: Arc::clone(&gate.activity),
        log_long_hold: host.log_long_hold,
        stop_over_budget: host.stop_over_budget,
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
    let key: GateKey = store_key(store)?;
    let gate: Option<Gate> = gates().get(&key).cloned();
    Ok(gate.and_then(|gate| current(&gate)).and_then(|holder| {
        let locked: Instant = *holder.locked.get()?;
        Some((holder.operation.clone(), locked.elapsed()))
    }))
}

/// This process's writer turns on `store` over the last minute; `None` before its first write.
pub(crate) fn writer_activity(
    store: &ControlStore,
) -> Result<Option<Arc<WriterActivity>>, ControlError> {
    let key: GateKey = store_key(store)?;
    Ok(gates().get(&key).map(|gate| Arc::clone(&gate.activity)))
}

/// The writer turns over the last minute of every store this process writes.
pub(crate) fn writer_activities() -> Vec<Arc<WriterActivity>> {
    gates()
        .values()
        .map(|gate| Arc::clone(&gate.activity))
        .collect()
}

/// The gate key of `store`.
fn store_key(store: &ControlStore) -> Result<GateKey, ControlError> {
    Ok(match store {
        ControlStore::Sqlite(path) => GateKey::Sqlite(path.canonicalize()?),
        ControlStore::Postgres(pool) => postgres_key(pool),
    })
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
