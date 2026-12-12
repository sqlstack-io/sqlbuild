//! Serialize durable appends before allocating their storage IDs.

use std::time::{Duration, Instant};

use chrono::Utc;

use crate::store::_helpers::long_transaction::long_transaction;
use crate::store::_helpers::open_sqlite::sqlite_session;
use crate::store::_helpers::writer_gate::{writer_held_for, writer_turn};
use crate::store::_helpers::writer_hold::{holding, postgres_session};
use crate::store::errors::ControlError;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

pub(crate) async fn begin(
    store: &ControlStore,
    mode: TransactionMode,
) -> Result<ControlTransaction, ControlError> {
    let mode: TransactionMode = match (store, mode) {
        (ControlStore::Sqlite(_), TransactionMode::RowWrite) => TransactionMode::Write,
        _ => mode,
    };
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
            tokio::task::spawn_blocking(move || sqlite_session(&path, mode, writer)).await??
        }
        ControlStore::Postgres(pool) => (postgres_session(pool, mode).await?, None),
    };
    let waited: Duration = waiting.elapsed();
    let taken: Instant = Instant::now();
    let transaction = ControlTransaction {
        connection: Some(connection),
        store: store.clone(),
        now: Utc::now(),
        mode,
        changes: Default::default(),
        notifications,
        seen_hold: current_turn.max(waited),
    };
    let transaction = match mode {
        TransactionMode::Migrate | TransactionMode::Publish => {
            long_transaction(transaction).await?
        }
        TransactionMode::Read | TransactionMode::Write | TransactionMode::RowWrite => transaction,
    };
    let transaction = refresh_clock(transaction).await?;
    Ok(holding(transaction, taken))
}
