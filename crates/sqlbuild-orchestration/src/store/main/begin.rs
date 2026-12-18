//! Serialize durable appends before allocating their storage IDs.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chrono::Utc;

use crate::health::main::note_request::note_request;
use crate::store::_helpers::long_transaction::long_transaction;
use crate::store::_helpers::open_sqlite::sqlite_session;
use crate::store::_helpers::postgres_pool::{login_rejected, refreshed_url};
use crate::store::_helpers::writer_gate::{writer_held_for, writer_turn};
use crate::store::_helpers::writer_hold::{holding, initial_clock, postgres_session};
use crate::store::errors::ControlError;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{Connection, ControlStore, ControlTransaction, TransactionMode};

pub(crate) async fn begin(
    store: &ControlStore,
    mode: TransactionMode,
) -> Result<ControlTransaction, ControlError> {
    #[cfg(test)]
    {
        crate::store::_helpers::statement_count::note_transaction(mode);
        crate::store::_helpers::statement_count::start_writer_turn(mode);
    }
    let writes: bool = matches!(mode, TransactionMode::Write | TransactionMode::Publish);
    let waiting: Instant = Instant::now();
    let mut current_turn = Duration::ZERO;
    let mut locked_at = None;
    let opened = async {
        Ok::<_, ControlError>(match store {
            ControlStore::Sqlite(path) => {
                let mut writer = None;
                if writes {
                    writer = Some(writer_turn(path).await?);
                } else {
                    current_turn = writer_held_for(path)?;
                }
                let path = path.clone();
                tokio::task::spawn_blocking(move || sqlite_session(&path, mode, writer)).await??
            }
            ControlStore::Postgres(pool) => {
                let (connection, at) = postgres_session_after_rotation(pool, mode).await?;
                locked_at = at;
                (connection, None)
            }
        })
    }
    .await;
    let waited: Duration = waiting.elapsed();
    if writes {
        note_writer_wait(waited);
    }
    let (connection, notifications) = opened?;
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
        TransactionMode::Read | TransactionMode::Write => transaction,
    };
    let transaction = initial_clock(transaction, locked_at).await?;
    Ok(holding(transaction, taken))
}

/// Count a writer turn that waited `waited` for its turn, connection and lock toward the API request the current task serves.
fn note_writer_wait(waited: Duration) {
    let micros: u64 = u64::try_from(waited.as_micros()).unwrap_or(u64::MAX);
    note_request(|timings| {
        let (turns, total, longest) = &timings.writer;
        turns.fetch_add(1, Ordering::Relaxed);
        total.fetch_add(micros, Ordering::Relaxed);
        longest.fetch_max(micros, Ordering::Relaxed);
    });
}

/// A session from `pool`; when PostgreSQL rejects the login and the pool's URL file now names another URL, one more try with it.
async fn postgres_session_after_rotation(
    pool: &sqlx_postgres::PgPool,
    mode: TransactionMode,
) -> Result<(Connection, Option<chrono::DateTime<Utc>>), ControlError> {
    let rejected = pool.connect_options();
    match postgres_session(pool, mode).await {
        Err(error) if login_rejected(&error) && refreshed_url(pool, &rejected).await => {
            postgres_session(pool, mode).await
        }
        result => result,
    }
}
