//! Serialize durable appends before allocating their storage IDs.

use std::time::{Duration, Instant};

use chrono::Utc;
use rusqlite::OpenFlags;
use rusqlite::config::DbConfig;

use crate::store::_helpers::changes::sqlite_changes;
use crate::store::_helpers::long_transaction::long_transaction;
use crate::store::_helpers::writer_gate::{writer_held_for, writer_turn};
use crate::store::constants::WRITER_LOCK_KEYS;
use crate::store::errors::ControlError;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{Connection, ControlStore, ControlTransaction, TransactionMode};

pub(crate) async fn begin(
    store: &ControlStore,
    mode: TransactionMode,
) -> Result<ControlTransaction, ControlError> {
    #[cfg(test)]
    crate::store::_helpers::statement_count::note_transaction(mode);
    let mut writer = None;
    let waiting: Instant = Instant::now();
    let mut current_turn = Duration::ZERO;
    let (connection, notifications) = match store {
        ControlStore::Sqlite(path) => {
            if matches!(mode, TransactionMode::Write | TransactionMode::Publish) {
                writer = Some(writer_turn(path).await?);
            } else {
                current_turn = writer_held_for(path)?;
            }
            let path = path.clone();
            tokio::task::spawn_blocking(move || {
                let connection = rusqlite::Connection::open_with_flags(
                    &path,
                    OpenFlags::SQLITE_OPEN_READ_WRITE
                        | OpenFlags::SQLITE_OPEN_CREATE
                        | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                connection.busy_timeout(Duration::from_secs(30))?;
                connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
                connection.execute_batch(match mode {
                    TransactionMode::Write | TransactionMode::Publish => {
                        "PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; BEGIN IMMEDIATE"
                    }
                    TransactionMode::Migrate => {
                        "PRAGMA synchronous=FULL; PRAGMA foreign_keys=OFF; BEGIN IMMEDIATE"
                    }
                    TransactionMode::Read => "PRAGMA foreign_keys=ON; PRAGMA query_only=ON; BEGIN",
                })?;
                let notifications = if mode != TransactionMode::Read {
                    Some(sqlite_changes(&path)?)
                } else {
                    None
                };
                Ok::<_, ControlError>((Connection::Sqlite(connection), notifications))
            })
            .await??
        }
        ControlStore::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            if mode != TransactionMode::Read {
                sqlx_core::query::query("SELECT pg_advisory_xact_lock($1, $2)")
                    .bind(WRITER_LOCK_KEYS.0)
                    .bind(WRITER_LOCK_KEYS.1)
                    .execute(&mut *transaction)
                    .await?;
            } else {
                sqlx_core::query::query(
                    "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY",
                )
                .execute(&mut *transaction)
                .await?;
            }
            (Connection::Postgres(transaction), None)
        }
    };
    let waited: Duration = waiting.elapsed();
    let writer_taken: Option<Instant> = (mode != TransactionMode::Read).then(Instant::now);
    let transaction = ControlTransaction {
        connection: Some(connection),
        store: store.clone(),
        now: Utc::now(),
        mode,
        changes: Default::default(),
        notifications,
        _writer: writer,
        writer_taken,
        seen_hold: current_turn.max(waited),
    };
    let transaction = match mode {
        TransactionMode::Migrate | TransactionMode::Publish => {
            long_transaction(transaction).await?
        }
        TransactionMode::Read | TransactionMode::Write => transaction,
    };
    refresh_clock(transaction).await
}
