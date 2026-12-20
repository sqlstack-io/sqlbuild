//! A writer that held the lock longer than a location's progress ping interval records when it let go, committed or abandoned, before any other writer can take the lock, so every server process can tell late pings from silence.

use std::time::Instant;

use chrono::{DateTime, TimeDelta, Utc};
use sqlx_core::executor::Executor;
use sqlx_core::row::Row;

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::store::_helpers::database::{postgres_query, sqlite_query};
use crate::store::_helpers::postgres_pool::{answer_deadline, within};
use crate::store::_helpers::writer_gate::postgres_writer_turn;
use crate::store::constants::{RECORD_HOLD_SQL, WRITER_LOCK_KEYS, WRITER_SAVEPOINT};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{
    Connection, ControlTransaction, Parameter, PostgresSession, TransactionMode, WriterHold,
    WriterTurn,
};

/// Record when this transaction's long hold ends, on the database clock, just before it commits.
pub(crate) async fn record_long_hold(
    transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    if let Some(writer) = transaction.writer() {
        writer.check_budget()?;
    }
    let held = transaction
        .connection
        .as_ref()
        .and_then(Connection::hold)
        .map(|hold| hold.taken.elapsed());
    #[cfg(test)]
    if let Some(held) = held {
        crate::store::_helpers::statement_count::note_hold(held);
        crate::store::_helpers::statement_count::note_hold_cpu();
    }
    let long = held.is_some_and(|held| held > WORK_PROGRESS_INTERVAL);
    if !long {
        return Ok(transaction);
    }
    #[cfg(test)]
    let counted = crate::store::_helpers::statement_count::statements_so_far();
    #[cfg(test)]
    let counted_rows = crate::store::_helpers::statement_count::rows_so_far();
    #[cfg(test)]
    let counted_turn = crate::store::_helpers::statement_count::writer_turn_so_far();
    let transaction = refresh_clock(transaction).await?;
    let ended_at: DateTime<Utc> = transaction.now;
    let (transaction, _) = query(
        transaction,
        RECORD_HOLD_SQL,
        vec![Parameter::Time(ended_at)],
    )
    .await?;
    #[cfg(test)]
    crate::store::_helpers::statement_count::restore_statements(counted);
    #[cfg(test)]
    crate::store::_helpers::statement_count::restore_rows(counted_rows);
    #[cfg(test)]
    crate::store::_helpers::statement_count::restore_writer_turn(counted_turn);
    Ok(transaction)
}

/// A SQLite writer dropped uncommitted after a long `hold` undoes its work and records the hold on its own connection, before its turn on the gate ends.
pub(crate) fn record_abandoned_sqlite(connection: &rusqlite::Connection, hold: Option<WriterHold>) {
    let Some(hold) = long_hold(hold) else {
        return;
    };
    drop(rollback_and_record_sqlite(connection, abandoned_at(hold)));
}

/// A PostgreSQL writer dropped uncommitted after a long `hold` undoes its work and records the hold in a task that still holds the transaction's lock and this process's writer `turn`.
pub(crate) fn record_abandoned_postgres(
    hold: Option<WriterHold>,
    transaction: Option<sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>>,
    turn: Option<WriterTurn>,
) {
    let (Some(hold), Some(transaction)) = (long_hold(hold), transaction) else {
        return;
    };
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let task = async move {
        let recorded = within(
            answer_deadline(TransactionMode::Write),
            rollback_and_record_postgres(transaction, hold),
        )
        .await;
        drop(turn);
        recorded
    };
    #[cfg(test)]
    if let Some(now) = crate::store::tests::clock_helpers::database_clock() {
        drop(
            runtime.spawn(crate::store::tests::clock_helpers::with_database_clock(
                now, task,
            )),
        );
        return;
    }
    drop(runtime.spawn(task));
}

fn long_hold(hold: Option<WriterHold>) -> Option<WriterHold> {
    hold.filter(|hold| hold.taken.elapsed() > WORK_PROGRESS_INTERVAL)
}

/// When an abandoned hold ends on the database clock: its start there plus how long it held.
fn abandoned_at(hold: WriterHold) -> DateTime<Utc> {
    #[cfg(test)]
    if let Some(now) = crate::store::tests::clock_helpers::database_clock() {
        return now;
    }
    hold.now + TimeDelta::from_std(hold.taken.elapsed()).unwrap_or_default()
}

fn rollback_and_record_sqlite(
    connection: &rusqlite::Connection,
    ended_at: DateTime<Utc>,
) -> Result<(), ControlError> {
    connection.execute_batch(&format!("ROLLBACK TO {WRITER_SAVEPOINT}"))?;
    sqlite_query(connection, RECORD_HOLD_SQL, &[Parameter::Time(ended_at)])?;
    connection.execute_batch("COMMIT")?;
    Ok(())
}

/// The hold ends once the rollback returns, after any statement cancelled mid-flight has drained.
async fn rollback_and_record_postgres(
    mut transaction: sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>,
    hold: WriterHold,
) -> Result<(), ControlError> {
    sqlx_core::query::query(&format!("ROLLBACK TO SAVEPOINT {WRITER_SAVEPOINT}"))
        .execute(&mut *transaction)
        .await?;
    postgres_query(
        &mut transaction,
        RECORD_HOLD_SQL,
        vec![Parameter::Time(abandoned_at(hold))],
    )
    .await?;
    transaction.commit().await?;
    Ok(())
}

/// Open a PostgreSQL transaction in `mode`; a writer first waits for this process's turn without a connection, then takes the writer lock and, unless migrating, sets the writer savepoint in the same simple-query batch, so the savepoint costs no round trip. Opening fails as an unreachable database once it hasn't finished by the statement limit and margin.
pub(crate) async fn postgres_session(
    pool: &sqlx_postgres::PgPool,
    mode: TransactionMode,
) -> Result<(Connection, Option<DateTime<Utc>>), ControlError> {
    let turn: Option<WriterTurn> = match mode {
        TransactionMode::Read => None,
        _ => Some(postgres_writer_turn(pool).await?),
    };
    let (transaction, locked_at) =
        within(answer_deadline(mode), open_transaction(pool, mode)).await?;
    Ok((
        Connection::Postgres(PostgresSession {
            transaction: Some(transaction),
            hold: None,
            turn,
        }),
        locked_at,
    ))
}

/// A transaction from `pool` set up for `mode`, holding the writer lock unless it only reads.
async fn open_transaction(
    pool: &sqlx_postgres::PgPool,
    mode: TransactionMode,
) -> Result<
    (
        sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>,
        Option<DateTime<Utc>>,
    ),
    ControlError,
> {
    let mut transaction = pool.begin().await?;
    let mut locked_at = None;
    if mode == TransactionMode::Read {
        sqlx_core::query::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *transaction)
            .await?;
    } else {
        let (class, object) = WRITER_LOCK_KEYS;
        let savepoint: String = match mode {
            TransactionMode::Migrate => String::new(),
            _ => format!("; SAVEPOINT {WRITER_SAVEPOINT}"),
        };
        let statement: String = format!(
            "SELECT clock_timestamp() FROM pg_advisory_xact_lock({class}, {object}){savepoint}"
        );
        let rows =
            Executor::fetch_all(&mut *transaction, sqlx_core::raw_sql::raw_sql(&statement)).await?;
        if mode == TransactionMode::Write {
            locked_at = Some(
                rows.first()
                    .ok_or_else(|| {
                        ControlError::Invalid("database clock did not return a timestamp".into())
                    })?
                    .try_get(0)?,
            );
        }
    }
    Ok((transaction, locked_at))
}

/// `transaction` with its writer hold, taken at `taken`, armed to record itself if abandoned, and its gate turn's lock stamped; a read or a migration has no hold.
pub(crate) fn holding(mut transaction: ControlTransaction, taken: Instant) -> ControlTransaction {
    if let Some(turn) = transaction.connection.as_ref().and_then(Connection::turn) {
        turn.holder.locked.get_or_init(|| taken);
    }
    let hold = WriterHold {
        now: transaction.now,
        taken,
    };
    let holds: bool = matches!(
        transaction.mode,
        TransactionMode::Write | TransactionMode::Publish
    );
    match transaction.connection.as_mut().filter(|_| holds) {
        Some(Connection::Sqlite(session)) => session.hold = Some(hold),
        Some(Connection::Postgres(session)) => session.hold = Some(hold),
        None => {}
    }
    transaction
}
/// A PostgreSQL write returns its timestamp with the lock. Other modes read it after setup.
pub(crate) async fn initial_clock(
    transaction: ControlTransaction,
    locked_at: Option<DateTime<Utc>>,
) -> Result<ControlTransaction, ControlError> {
    #[cfg(test)]
    let locked_at = crate::store::tests::clock_helpers::database_clock().or(locked_at);
    match locked_at {
        Some(now) => Ok(ControlTransaction { now, ..transaction }),
        None => refresh_clock(transaction).await,
    }
}
