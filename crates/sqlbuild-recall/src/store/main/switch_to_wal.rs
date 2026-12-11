//! `switch_to_wal`: make a SQLite database a WAL database, waiting out another connection doing the same.

use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode};

use crate::store::constants::WAL_SWITCH_PAUSE;

/// The journal mode once `connection`'s database is asked to be a WAL database. Making a new file one takes an exclusive lock, and when another connection is making the same file one at that moment, SQLite answers busy at once instead of waiting, as waiting could deadlock; so this asks again until `wait` has passed.
pub fn switch_to_wal(connection: &Connection, wait: Duration) -> rusqlite::Result<String> {
    let deadline = Instant::now() + wait;
    loop {
        match connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0)) {
            Err(error)
                if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(WAL_SWITCH_PAUSE);
            }
            switched => return switched,
        }
    }
}
