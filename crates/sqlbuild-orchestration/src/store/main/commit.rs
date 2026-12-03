//! Commit facts and their projections together.

use crate::health::main::note_session_cut_off::note_session_cut_off;
use crate::store::_helpers::changes::resolve_changes;
use crate::store::_helpers::writer_hold::record_long_hold;
use crate::store::constants::LARGE_WAL_BYTES;
use crate::store::errors::ControlError;
use crate::store::models::{Connection, ControlTransaction};

pub(crate) async fn commit(transaction: ControlTransaction) -> Result<(), ControlError> {
    let (transaction, messages) = resolve_changes(transaction).await?;
    let mut transaction = record_long_hold(transaction).await?;
    let store = transaction.store.clone();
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
                if let Err(error) = sqlx_core::query::query(
                    "SELECT pg_notify('sqb_changes_' || md5(current_schema()), $1)",
                )
                .bind(payload)
                .execute(&mut **session.transaction()?)
                .await
                {
                    note_session_cut_off(&store, &error);
                    return Err(error.into());
                }
            }
            session.hold = None;
            let transaction = session
                .transaction
                .take()
                .ok_or_else(|| ControlError::Invalid("transaction has already finished".into()))?;
            if let Err(error) = transaction.commit().await {
                note_session_cut_off(&store, &error);
                return Err(error.into());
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
