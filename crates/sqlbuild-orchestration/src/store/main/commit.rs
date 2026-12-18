//! Commit facts and their projections together.

use crate::store::_helpers::changes::resolve_changes;
use crate::store::_helpers::database::prefixed;
use crate::store::_helpers::postgres_pool::{answer_deadline, connection_lost, within};
use crate::store::_helpers::writer_hold::record_long_hold;
use crate::store::constants::LARGE_WAL_BYTES;
use crate::store::errors::ControlError;
use crate::store::models::{Connection, ControlTransaction};
use crate::store_notes::main::note_session_cut_off::note_session_cut_off;

pub(crate) async fn commit(transaction: ControlTransaction) -> Result<(), ControlError> {
    let (transaction, messages) = resolve_changes(transaction).await?;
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
            let notifications = transaction.notifications.take();
            tokio::task::spawn_blocking(move || {
                connection.execute_batch("COMMIT")?;
                if notifications.is_some() {
                    drop(truncate_large_wal(&connection));
                }
                if let Some(sender) = notifications {
                    for message in messages {
                        let _ = sender.send(message);
                    }
                }
                Ok::<_, rusqlite::Error>(())
            })
            .await??;
        }
        Connection::Postgres(mut session) => {
            for message in messages {
                let payload = serde_json::to_string(&message)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?;
                let notified = within(
                    deadline,
                    sqlx_core::query::query(&prefixed(
                        "SELECT pg_notify('{prefix}changes_' || md5(current_schema()), $1)",
                    ))
                    .bind(payload)
                    .execute(&mut **session.transaction()?),
                )
                .await;
                if let Err(error) = notified {
                    if let ControlError::Database(cause) = &error {
                        note_session_cut_off(&store, cause);
                    }
                    if connection_lost(&error) {
                        session.hold = None;
                    }
                    return Err(error);
                }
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
