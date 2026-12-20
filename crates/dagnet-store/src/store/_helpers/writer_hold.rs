//! A writer that held the lock longer than a location's progress ping interval records when it let go, committed or abandoned, before any other writer can take the lock, so every server process can tell late pings from silence.

use std::time::Instant;

use chrono::{DateTime, TimeDelta, Utc};
use sqlx_core::executor::Executor;
use sqlx_core::row::Row;

use crate::store::_helpers::database::{postgres_query, prefixed, sqlite_query};
use crate::store::_helpers::postgres_pool::{answer_deadline, within};
use crate::store::_helpers::writer_gate::postgres_writer_turn;
use crate::store::constants::{LONG_WRITER_HOLD, RECORD_HOLD_SQL, WRITER_SAVEPOINT};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::refresh_clock::refresh_clock;
use crate::store::models::{
    Connection, ControlTransaction, Parameter, PostgresSession, PostgresStore, TransactionMode,
    WriterHold, WriterTurn,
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
    #[cfg(any(test, feature = "test-support"))]
    if let Some(held) = held {
        crate::store::testing::note_hold(held);
        #[cfg(feature = "test-support")]
        crate::store::_helpers::writer_cpu::note_hold_cpu();
    }
    let long = held.is_some_and(|held| held > LONG_WRITER_HOLD);
    if !long {
        return Ok(transaction);
    }
    #[cfg(any(test, feature = "test-support"))]
    let counted = crate::store::testing::statements_so_far();
    #[cfg(any(test, feature = "test-support"))]
    let counted_rows = crate::store::testing::rows_so_far();
    #[cfg(any(test, feature = "test-support"))]
    let counted_turn = crate::store::testing::writer_turn_so_far();
    let transaction = refresh_clock(transaction).await?;
    let ended_at: DateTime<Utc> = transaction.now;
    let (transaction, _) = query(
        transaction,
        RECORD_HOLD_SQL,
        vec![Parameter::Time(ended_at)],
    )
    .await?;
    #[cfg(any(test, feature = "test-support"))]
    crate::store::testing::restore_statements(counted);
    #[cfg(any(test, feature = "test-support"))]
    crate::store::testing::restore_rows(counted_rows);
    #[cfg(any(test, feature = "test-support"))]
    crate::store::testing::restore_writer_turn(counted_turn);
    Ok(transaction)
}

/// A SQLite writer dropped uncommitted after a long `hold` undoes its work and records the hold on its own connection, before its turn on the gate ends.
pub(crate) fn record_abandoned_sqlite(connection: &rusqlite::Connection, hold: Option<WriterHold>) {
    let Some(hold) = long_hold(hold) else {
        return;
    };
    drop(rollback_and_record_sqlite(connection, hold));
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
    #[cfg(any(test, feature = "test-support"))]
    if let Some(now) = crate::store::testing::database_clock() {
        drop(runtime.spawn(crate::store::testing::with_database_clock(now, task)));
        return;
    }
    drop(runtime.spawn(task));
}

fn long_hold(hold: Option<WriterHold>) -> Option<WriterHold> {
    hold.filter(|hold| hold.taken.elapsed() > LONG_WRITER_HOLD)
}

/// When an abandoned hold ends on the database clock: its start there plus how long it held.
fn abandoned_at(hold: WriterHold) -> DateTime<Utc> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(now) = crate::store::testing::database_clock() {
        return now;
    }
    hold.now + TimeDelta::from_std(hold.taken.elapsed()).unwrap_or_default()
}

fn rollback_and_record_sqlite(
    connection: &rusqlite::Connection,
    hold: WriterHold,
) -> Result<(), ControlError> {
    connection.execute_batch(&prefixed(
        &format!("ROLLBACK TO {WRITER_SAVEPOINT}"),
        hold.prefix,
    ))?;
    sqlite_query(
        connection,
        &prefixed(RECORD_HOLD_SQL, hold.prefix),
        &[Parameter::Time(abandoned_at(hold))],
    )?;
    connection.execute_batch("COMMIT")?;
    Ok(())
}

/// The hold ends once the rollback returns, after any statement cancelled mid-flight has drained.
async fn rollback_and_record_postgres(
    mut transaction: sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>,
    hold: WriterHold,
) -> Result<(), ControlError> {
    sqlx_core::query::query(&prefixed(
        &format!("ROLLBACK TO SAVEPOINT {WRITER_SAVEPOINT}"),
        hold.prefix,
    ))
    .execute(&mut *transaction)
    .await?;
    postgres_query(
        &mut transaction,
        &prefixed(RECORD_HOLD_SQL, hold.prefix),
        vec![Parameter::Time(abandoned_at(hold))],
    )
    .await?;
    transaction.commit().await?;
    Ok(())
}

/// Open a PostgreSQL transaction in `mode`; a writer first waits for this process's turn without a connection, then takes the writer lock and, unless migrating, sets the writer savepoint in the same simple-query batch, so the savepoint costs no round trip. Opening fails as an unreachable database once it hasn't finished by the statement limit and margin.
pub(crate) async fn postgres_session(
    pool: &PostgresStore,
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
    pool: &PostgresStore,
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
        let (class, object) = pool.host.writer_lock;
        let savepoint: String = match mode {
            TransactionMode::Migrate => String::new(),
            _ => format!("; SAVEPOINT {WRITER_SAVEPOINT}"),
        };
        let statement: String = format!(
            "SELECT clock_timestamp() FROM pg_advisory_xact_lock({class}, {object}){savepoint}"
        );
        let rows = Executor::fetch_all(
            &mut *transaction,
            sqlx_core::raw_sql::raw_sql(&prefixed(&statement, pool.host.prefix)),
        )
        .await?;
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
        prefix: transaction.store.host().prefix,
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
    #[cfg(any(test, feature = "test-support"))]
    let locked_at = crate::store::testing::database_clock().or(locked_at);
    match locked_at {
        Some(now) => Ok(ControlTransaction { now, ..transaction }),
        None => refresh_clock(transaction).await,
    }
}
