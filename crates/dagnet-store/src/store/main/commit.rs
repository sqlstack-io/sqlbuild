//! Commit facts and their projections together.

use crate::store::_helpers::database::prefixed;
use crate::store::_helpers::postgres_pool::{answer_deadline, connection_lost, within};
use crate::store::_helpers::writer_hold::record_long_hold;
use crate::store::constants::LARGE_WAL_BYTES;
use crate::store::errors::ControlError;
use crate::store::models::{
    Connection, ControlStore, ControlTransaction, PostgresSession, TransactionMode,
};
use crate::store_notes::main::note_session_cut_off::note_session_cut_off;

/// Resolve the transaction's changes, count their notice toward the writer budget, and commit facts and notices together.
pub async fn commit(mut transaction: ControlTransaction) -> Result<(), ControlError> {
    let keys = std::mem::take(&mut transaction.changes.0);
    let (transaction, resolved) = (transaction.store.host().resolve)(transaction, keys).await?;
    if !resolved.notices.is_empty()
        && let (Some(Connection::Postgres(_)), Some(writer)) =
            (&transaction.connection, transaction.writer())
    {
        writer
            .statements
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let mut transaction = record_long_hold(transaction).await?;
    let store = transaction.store.clone();
    let deadline = answer_deadline(transaction.mode);
    match transaction
        .connection
        .take()
        .ok_or_else(|| ControlError::Invalid("transaction has already finished".into()))?
    {
        Connection::Sqlite(mut connection) => {
            connection.hold = None;
            let writes = transaction.mode != TransactionMode::Read;
            tokio::task::spawn_blocking(move || {
                connection.execute_batch("COMMIT")?;
                if writes {
                    drop(truncate_large_wal(&connection));
                }
                if let Some(delivery) = resolved.after_commit {
                    delivery.deliver();
                }
                Ok::<_, rusqlite::Error>(())
            })
            .await??;
        }
        Connection::Postgres(mut session) => {
            if !resolved.notices.is_empty() {
                session = notify(
                    session,
                    &store,
                    &resolved.notices,
                    (transaction.mode, deadline),
                )
                .await?;
            }
            session.hold = None;
            let transaction = session
                .transaction
                .take()
                .ok_or_else(|| ControlError::Invalid("transaction has already finished".into()))?;
            if let Err(error) = within(deadline, transaction.commit()).await {
                if let ControlError::Database(cause) = &error {
                    note_session_cut_off(&store, cause);
                }
                return Err(error);
            }
        }
    }
    Ok(())
}

/// Send every change notice of the transaction in one `pg_notify` statement before it commits.
async fn notify(
    mut session: PostgresSession,
    store: &ControlStore,
    notices: &[String],
    (mode, deadline): (TransactionMode, std::time::Duration),
) -> Result<PostgresSession, ControlError> {
    let notified = within(
        deadline,
        sqlx_core::query::query(&prefixed(
            "SELECT COUNT(pg_notify('{prefix}changes_' || md5(current_schema()), payload)) \
             FROM jsonb_array_elements_text(CAST($1 AS JSONB)) AS changes(payload)",
            store.host().prefix,
        ))
        .bind(serde_json::json!(notices))
        .execute(&mut **session.transaction()?),
    )
    .await;
    #[cfg(any(test, feature = "test-support"))]
    crate::store::testing::count_statement(
        mode,
        0,
        &notified
            .as_ref()
            .map(|_| vec![crate::store::types::Row::new()]),
    );
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = mode;
    if let Err(error) = notified {
        if let ControlError::Database(cause) = &error {
            note_session_cut_off(store, cause);
        }
        if connection_lost(&error) {
            session.hold = None;
        }
        return Err(error);
    }
    Ok(session)
}

/// Reset a WAL a large transaction left, which slows reads, unless readers hold it; best effort.
fn truncate_large_wal(connection: &rusqlite::Connection) -> Result<(), rusqlite::Error> {
    let Some(database) = connection.path() else {
        return Ok(());
    };
    let large = std::fs::metadata(format!("{database}-wal"))
        .is_ok_and(|metadata| metadata.len() > LARGE_WAL_BYTES);
    if large {
        connection.busy_timeout(std::time::Duration::ZERO)?;
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    }
    Ok(())
}
