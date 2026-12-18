//! Configure a file-backed SQLite control store without interpreting filenames as URIs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::OpenFlags;
use rusqlite::config::DbConfig;

use crate::store::_helpers::changes::sqlite_changes;
use crate::store::_helpers::database::prefixed;
use crate::store::constants::{SQLITE_BUSY_WAIT, WAL_SWITCH_PAUSE, WRITER_SAVEPOINT};
use crate::store::errors::ControlError;
use crate::store::models::{
    ChangeMessage, Connection, ControlStore, SqliteSession, SqliteStore, TransactionMode,
    WriterTurn,
};

pub(crate) fn sqlite_path(url: &str) -> Result<PathBuf, ControlError> {
    let path = Path::new(url.strip_prefix("sqlite://").unwrap_or(url)).to_path_buf();
    if path.as_os_str().is_empty()
        || path == Path::new(":memory:")
        || url.contains("://") && !url.starts_with("sqlite://")
    {
        return Err(ControlError::Invalid(
            "control-store URL must name PostgreSQL or a SQLite file".into(),
        ));
    }
    Ok(path)
}

pub(crate) fn open_sqlite(path: PathBuf) -> Result<ControlStore, ControlError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let absolute = std::env::current_dir()?.join(path);
    let path =
        if absolute.exists() {
            absolute.canonicalize()?
        } else {
            absolute
                .parent()
                .ok_or_else(|| ControlError::Invalid("control store requires a filename".into()))?
                .canonicalize()?
                .join(absolute.file_name().ok_or_else(|| {
                    ControlError::Invalid("control store requires a filename".into())
                })?)
        };
    let connection = rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
            | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(SQLITE_BUSY_WAIT)?;
    connection.execute_batch("PRAGMA auto_vacuum=INCREMENTAL")?;
    use_wal(&connection)?;
    connection.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    Ok(ControlStore::Sqlite(SqliteStore {
        path,
        _keeper: Arc::new(Mutex::new(connection)),
    }))
}

/// Make the store a WAL database. Making a new file one takes an exclusive lock, and when another connection is making the same file one at the same moment, SQLite answers busy at once instead of waiting, as waiting could deadlock; so try again until the busy wait has passed.
fn use_wal(connection: &rusqlite::Connection) -> Result<(), ControlError> {
    let deadline = std::time::Instant::now() + SQLITE_BUSY_WAIT;
    loop {
        match connection.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())) {
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::DatabaseBusy
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(WAL_SWITCH_PAUSE);
            }
            opened => return Ok(opened?),
        }
    }
}

/// Open a SQLite transaction in `mode`; a writer sets the writer savepoint inside its `BEGIN IMMEDIATE` batch and keeps its gate `turn` until the session ends.
pub(crate) fn sqlite_session(
    path: &std::path::Path,
    mode: TransactionMode,
    turn: Option<WriterTurn>,
) -> Result<
    (
        Connection,
        Option<tokio::sync::broadcast::Sender<ChangeMessage>>,
    ),
    ControlError,
> {
    let connection = rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(SQLITE_BUSY_WAIT)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    connection.execute_batch(&prefixed(&match mode {
        TransactionMode::Write | TransactionMode::Publish => format!(
            "PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; BEGIN IMMEDIATE; \
             SAVEPOINT {WRITER_SAVEPOINT}"
        ),
        TransactionMode::Migrate => {
            "PRAGMA synchronous=FULL; PRAGMA foreign_keys=OFF; BEGIN IMMEDIATE".into()
        }
        TransactionMode::Read => "PRAGMA foreign_keys=ON; PRAGMA query_only=ON; BEGIN".into(),
    }))?;
    let notifications = if mode != TransactionMode::Read {
        Some(sqlite_changes(path)?)
    } else {
        None
    };
    let session = SqliteSession {
        connection,
        hold: None,
        turn,
    };
    Ok((Connection::Sqlite(session), notifications))
}
