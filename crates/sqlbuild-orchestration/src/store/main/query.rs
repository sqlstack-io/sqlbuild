//! Execute inside an owned transaction, without blocking an async runtime on SQLite.

use std::sync::atomic::Ordering;

use crate::health::main::note_request::note_request;
use crate::health::main::note_session_cut_off::note_session_cut_off;
use crate::store::_helpers::database::{postgres_query, sqlite_query};
use crate::store::_helpers::postgres_pool::{answer_deadline, connection_lost, within};
use crate::store::errors::ControlError;
use crate::store::models::{
    Connection, ControlStore, ControlTransaction, Parameter, PostgresSession, TransactionMode,
};
use crate::store::types::Row;

/// Runs `sql` in `transaction`. A PostgreSQL statement unanswered past its limit and margin fails as an unreachable database, and its session leaves no hold to record, since nothing more can be sent on it. A read PostgreSQL stopped at its statement limit is that read's own failure, `ReadTimedOut`: the database answered, so its health stands. Any other cut-off session is kept for the health probe. The statement counts toward the current request's store time whether or not it fails.
pub(crate) async fn query(
    mut transaction: ControlTransaction,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    #[cfg(test)]
    let mut steps: u64 = 0;
    let started: std::time::Instant = std::time::Instant::now();
    if let Some(writer) = transaction.writer() {
        writer.statements.fetch_add(1, Ordering::Relaxed);
        writer.check_budget()?;
    }
    let connection = transaction
        .connection
        .take()
        .ok_or_else(|| ControlError::Invalid("transaction has already finished".into()))?;
    let rows: Result<Vec<Row>, ControlError> = match connection {
        Connection::Sqlite(connection) => {
            let sql = sql.to_owned();
            let (connection, result) = tokio::task::spawn_blocking(move || {
                let result = sqlite_query(&connection, &sql, &parameters);
                #[cfg(test)]
                let result = result.map(|rows| {
                    (
                        rows,
                        crate::store::_helpers::statement_count::taken_sqlite_steps(),
                    )
                });
                (connection, result)
            })
            .await?;
            #[cfg(test)]
            let result = result.map(|(rows, taken)| {
                steps = taken;
                rows
            });
            transaction.connection = Some(Connection::Sqlite(connection));
            result
        }
        Connection::Postgres(connection) => {
            let (connection, result) = postgres_statement(
                connection,
                (transaction.mode, &transaction.store),
                (sql, parameters),
            )
            .await;
            transaction.connection = Some(Connection::Postgres(connection));
            result
        }
    };
    #[cfg(test)]
    crate::store::_helpers::statement_count::count_statement(transaction.mode, steps, &rows);
    note_request(|timings| {
        timings.store.0.fetch_add(1, Ordering::Relaxed);
        let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        timings.store.1.fetch_add(micros, Ordering::Relaxed);
    });
    Ok((transaction, rows?))
}

/// Run `sql` on `session`, answered within its mode's limit, and hand the session back; a session that stops answering leaves no hold to record.
async fn postgres_statement(
    mut session: PostgresSession,
    (mode, store): (TransactionMode, &ControlStore),
    (sql, parameters): (&str, Vec<Parameter>),
) -> (PostgresSession, Result<Vec<Row>, ControlError>) {
    let statement = match session.transaction() {
        Ok(transaction) => {
            within(
                answer_deadline(mode),
                postgres_query(transaction, sql, parameters),
            )
            .await
        }
        Err(error) => Err(error),
    };
    let result = match statement {
        Err(ControlError::Database(error))
            if mode == TransactionMode::Read && ControlError::statement_timed_out(&error) =>
        {
            Err(ControlError::ReadTimedOut(error))
        }
        Err(ControlError::Database(error)) => {
            note_session_cut_off(store, &error);
            Err(ControlError::Database(error))
        }
        other => other,
    };
    if result.as_ref().is_err_and(connection_lost) {
        session.hold = None;
    }
    (session, result)
}
