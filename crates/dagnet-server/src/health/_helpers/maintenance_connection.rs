use crate::health::constants::CHECKPOINT_READER_WAIT_MS;
use rusqlite::config::DbConfig;
use std::time::Duration;

/// Bound the wait for readers and leave checkpointing to the scheduled pass.
pub(crate) fn maintenance_connection(
    path: impl AsRef<std::path::Path>,
) -> rusqlite::Result<rusqlite::Connection> {
    let connection = rusqlite::Connection::open(path)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    connection.busy_timeout(Duration::from_millis(CHECKPOINT_READER_WAIT_MS))?;
    Ok(connection)
}
