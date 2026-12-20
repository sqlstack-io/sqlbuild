//! Test support for a host's own store tests: per-task counts of the statements, transactions and writer turns the store runs, a database clock a task steps instead of waiting, a shorter wait for the database's answer, and whether an error lost the connection.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::store::errors::ControlError;
use crate::store::models::{TransactionMode, WriterTurnCount};

tokio::task_local! {
    /// The statements issued so far by a task that counts them.
    pub static STATEMENTS: Cell<usize>;
    /// The transactions begun so far by a task that records them, in order, by mode.
    pub static TRANSACTIONS: RefCell<Vec<TransactionMode>>;
    /// The longest a writer of a task that records them held the writer lock before it committed.
    pub static LONGEST_HOLD: Cell<Duration>;
    /// For a task that records them, this process's CPU time when its writer took the lock, and the most CPU time any of its writers used holding it, until it committed or was stopped at the writer budget; `None` when the platform reported none.
    pub static HOLD_CPU: Cell<(Option<Duration>, Option<Duration>)>;
    /// For a task that records them, the statements and SQLite VM steps of the writer turn it runs now, and the most of each any of its writer turns took.
    pub static WRITER_TURN: Cell<WriterTurnCount>;
    /// The rows a task's statements returned so far, when it counts them.
    pub static ROWS: Cell<usize>;
    /// Each transaction begun so far by a task that records them, in order, by mode with the statements it issued.
    pub static TURNS: RefCell<Vec<(TransactionMode, usize)>>;
}

thread_local! {
    /// The VM steps of the SQLite statement this thread ran last, handed back to the task that issued it.
    static SQLITE_STEPS: Cell<u64> = const { Cell::new(0) };
}

/// Count one statement and, when it succeeded, the rows in its `result`, when the current task counts them, and against its latest transaction when it records turns, and when it records writer turns, the statement and its SQLite VM `steps` toward a writer's turn.
pub fn count_statement<E>(
    mode: TransactionMode,
    steps: u64,
    result: &Result<Vec<crate::store::types::Row>, E>,
) {
    let _ = STATEMENTS.try_with(|count| count.set(count.get() + 1));
    let _ = TURNS.try_with(|turns| {
        turns
            .borrow_mut()
            .last_mut()
            .into_iter()
            .for_each(|(_, statements)| *statements += 1);
    });
    let returned: usize = result.as_ref().map_or(0, Vec::len);
    let _ = ROWS.try_with(|count| count.set(count.get() + returned));
    let _ = matches!(mode, TransactionMode::Write | TransactionMode::Publish).then(|| {
        WRITER_TURN.try_with(|turn| {
            let WriterTurnCount { now, most } = turn.get();
            let now = (now.0 + 1, now.1 + steps);
            turn.set(WriterTurnCount {
                now,
                most: (most.0.max(now.0), most.1.max(now.1)),
            });
        })
    });
}

/// A writer's turn starts with nothing counted.
pub fn start_writer_turn(mode: TransactionMode) {
    let _ = matches!(mode, TransactionMode::Write | TransactionMode::Publish).then(|| {
        WRITER_TURN.try_with(|turn| {
            turn.set(WriterTurnCount {
                now: (0, 0),
                ..turn.get()
            });
        })
    });
}

/// The writer turn counts so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_writer_turn`, as it does statements.
pub fn writer_turn_so_far() -> Result<WriterTurnCount, impl std::error::Error> {
    WRITER_TURN.try_with(Cell::get)
}

/// Set the writer turn counts back to `counted`, from `writer_turn_so_far`.
pub fn restore_writer_turn<E>(counted: Result<WriterTurnCount, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = WRITER_TURN.try_with(|turn| turn.set(counted));
}

/// Keep the VM steps of the SQLite statement this thread just ran.
pub fn note_sqlite_steps(steps: i32) {
    SQLITE_STEPS.with(|kept| kept.set(u64::try_from(steps).unwrap_or(0)));
}

/// The VM steps of the SQLite statement this thread ran last.
pub fn taken_sqlite_steps() -> u64 {
    SQLITE_STEPS.with(|kept| kept.replace(0))
}

/// The statements counted so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_statements`: it runs only when a step ran slowly, so counting it would make a count depend on time.
pub fn statements_so_far() -> Result<usize, impl std::error::Error> {
    STATEMENTS.try_with(Cell::get)
}

/// Set the count back to `counted`, from `statements_so_far`; a task that doesn't count statements has nothing to set.
pub fn restore_statements<E>(counted: Result<usize, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = STATEMENTS.try_with(|count| {
        let since = count.get().saturating_sub(counted);
        count.set(counted);
        let _ = TURNS.try_with(|turns| {
            turns
                .borrow_mut()
                .last_mut()
                .into_iter()
                .for_each(|(_, statements)| *statements = statements.saturating_sub(since));
        });
    });
}

/// The rows counted so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_rows`, as it does statements.
pub fn rows_so_far() -> Result<usize, impl std::error::Error> {
    ROWS.try_with(Cell::get)
}

/// Set the row count back to `counted`, from `rows_so_far`; a task that doesn't count rows has nothing to set.
pub fn restore_rows<E>(counted: Result<usize, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = ROWS.try_with(|count| count.set(counted));
}

/// Record one transaction when the current task records them.
pub fn note_transaction(mode: TransactionMode) {
    let _ = TRANSACTIONS.try_with(|begun| begun.borrow_mut().push(mode));
    let _ = TURNS.try_with(|turns| turns.borrow_mut().push((mode, 0)));
}

/// Record how long a committing writer held the lock when the current task records holds.
pub fn note_hold(held: Duration) {
    let _ = LONGEST_HOLD.try_with(|longest| longest.set(longest.get().max(held)));
}

tokio::task_local! {
    static DATABASE_NOW: Cell<DateTime<Utc>>;
}

/// Every transaction `future` begins reads the database clock from this task instead of the store.
pub async fn with_database_clock<T>(start: DateTime<Utc>, future: impl Future<Output = T>) -> T {
    DATABASE_NOW.scope(Cell::new(start), future).await
}

pub fn set_database_clock(now: DateTime<Utc>) {
    DATABASE_NOW.with(|clock| clock.set(now));
}

pub fn database_clock() -> Option<DateTime<Utc>> {
    DATABASE_NOW.try_with(Cell::get).ok()
}

tokio::task_local! {
    static ANSWER_DEADLINE: Duration;
}

/// Every wait for the control database's answer inside `future` ends after `limit` instead of its own limit.
pub async fn with_answer_deadline<T>(limit: Duration, future: impl Future<Output = T>) -> T {
    ANSWER_DEADLINE.scope(limit, future).await
}

/// The wait a test set with `with_answer_deadline`, if any.
pub fn answer_deadline() -> Option<Duration> {
    ANSWER_DEADLINE.try_with(|limit| *limit).ok()
}

/// Whether `error` means the session stopped answering, so nothing more can be sent on it.
#[must_use]
pub fn connection_lost(error: &ControlError) -> bool {
    crate::store::_helpers::postgres_pool::connection_lost(error)
}

/// Run one statement on a fixture's own SQLite connection, as the store runs it.
pub fn sqlite_query(
    connection: &rusqlite::Connection,
    sql: &str,
    parameters: &[crate::store::models::Parameter],
) -> Result<Vec<crate::store::types::Row>, ControlError> {
    crate::store::_helpers::database::sqlite_query(connection, sql, parameters)
}

/// Run one statement in a fixture's own PostgreSQL transaction, as the store runs it.
pub async fn postgres_query(
    transaction: &mut sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>,
    sql: &str,
    parameters: Vec<crate::store::models::Parameter>,
) -> Result<Vec<crate::store::types::Row>, ControlError> {
    crate::store::_helpers::database::postgres_query(transaction, sql, parameters).await
}

/// Hold the database's writer lock and this process's writer gate without starting a store operation, so a test can inject contention.
pub async fn writer_fault(
    store: &crate::store::models::ControlStore,
) -> crate::store::models::Connection {
    use crate::store::models::{ControlStore, TransactionMode};
    let ControlStore::Postgres(postgres) = store else {
        let ControlStore::Sqlite(sqlite) = store else {
            unreachable!()
        };
        let turn = crate::store::_helpers::writer_gate::writer_turn(sqlite)
            .await
            .expect("writer gate");
        return crate::store::_helpers::open_sqlite::sqlite_session(
            &sqlite.path,
            (TransactionMode::Write, sqlite.host.prefix),
            Some(turn),
        )
        .expect("writer lock");
    };
    crate::store::_helpers::writer_hold::postgres_session(postgres, TransactionMode::Write)
        .await
        .expect("writer lock")
        .0
}

/// `transaction` as one that has held the writer lock since `taken`, as a stalled operation would hand it to commit or abandonment.
#[must_use]
pub fn holding(
    transaction: crate::store::models::ControlTransaction,
    taken: std::time::Instant,
) -> crate::store::models::ControlTransaction {
    crate::store::_helpers::writer_hold::holding(transaction, taken)
}

#[cfg(feature = "test-support")]
/// Note this process's CPU time as a writer takes the lock, when the current task records holds' CPU time.
pub(crate) fn note_lock_taken() {
    let _ = HOLD_CPU.try_with(|cpu| cpu.set((process_cpu(), cpu.get().1)));
}

#[cfg(feature = "test-support")]
/// Record the CPU time this process used since the current task's writer took the lock, as it commits or is stopped.
pub(crate) fn note_hold_cpu() {
    let _ = HOLD_CPU.try_with(|cpu| {
        let (taken, most) = cpu.get();
        let used: Option<Duration> = taken.zip(process_cpu()).map(|(taken, now)| now - taken);
        cpu.set((None, most.max(used)));
    });
}

#[cfg(feature = "test-support")]
/// The user and system CPU time every thread of this process has used, `None` when the platform doesn't report it.
fn process_cpu() -> Option<Duration> {
    #[cfg(unix)]
    {
        let now = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
        Some(Duration::new(
            u64::try_from(now.tv_sec).unwrap_or_default(),
            u32::try_from(now.tv_nsec).unwrap_or_default(),
        ))
    }
    #[cfg(windows)]
    {
        dagnet_process::cpu_time::main::process_cpu_time::process_cpu_time()
    }
    #[cfg(not(any(unix, windows)))]
    None
}
