//! Test-only counts of the store statements and transactions one task issues.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::store::models::{TransactionMode, WriterTurnCount};

tokio::task_local! {
    /// The statements issued so far by a task that counts them.
    pub(crate) static STATEMENTS: Cell<usize>;
    /// The transactions begun so far by a task that records them, in order, by mode.
    pub(crate) static TRANSACTIONS: RefCell<Vec<TransactionMode>>;
    /// The longest a writer of a task that records them held the writer lock before it committed.
    pub(crate) static LONGEST_HOLD: Cell<Duration>;
    /// For a task that records them, this process's CPU time when its writer took the lock, and the most CPU time any of its writers used holding it, until it committed or was stopped at the writer budget; `None` when the platform reported none.
    pub(crate) static HOLD_CPU: Cell<(Option<Duration>, Option<Duration>)>;
    /// The node definitions decoded so far for a task that counts them, outside the shared whole-snapshot decode.
    pub(crate) static DECODED: Cell<usize>;
    /// For a task that records them, the statements and SQLite VM steps of the writer turn it runs now, and the most of each any of its writer turns took.
    pub(crate) static WRITER_TURN: Cell<WriterTurnCount>;
    /// The rows a task's statements returned so far, when it counts them.
    pub(crate) static ROWS: Cell<usize>;
    /// Each transaction begun so far by a task that records them, in order, by mode with the statements it issued.
    pub(crate) static TURNS: RefCell<Vec<(TransactionMode, usize)>>;
}

thread_local! {
    /// The VM steps of the SQLite statement this thread ran last, handed back to the task that issued it.
    static SQLITE_STEPS: Cell<u64> = const { Cell::new(0) };
}

/// Count one statement and, when it succeeded, the rows in its `result`, when the current task counts them, and against its latest transaction when it records turns, and when it records writer turns, the statement and its SQLite VM `steps` toward a writer's turn.
pub(crate) fn count_statement<E>(
    mode: TransactionMode,
    steps: u64,
    result: &Result<Vec<crate::store::types::Row>, E>,
) {
    let _ = STATEMENTS.try_with(|count| count.set(count.get() + 1));
    let _ = TURNS.try_with(|turns| {
        if let Some((_, statements)) = turns.borrow_mut().last_mut() {
            *statements += 1;
        }
    });
    if let Ok(rows) = result {
        let _ = ROWS.try_with(|count| count.set(count.get() + rows.len()));
    }
    if !matches!(mode, TransactionMode::Write | TransactionMode::Publish) {
        return;
    }
    let _ = WRITER_TURN.try_with(|turn| {
        let WriterTurnCount { now, most } = turn.get();
        let now = (now.0 + 1, now.1 + steps);
        turn.set(WriterTurnCount {
            now,
            most: (most.0.max(now.0), most.1.max(now.1)),
        });
    });
}

/// A writer's turn starts with nothing counted.
pub(crate) fn start_writer_turn(mode: TransactionMode) {
    if !matches!(mode, TransactionMode::Write | TransactionMode::Publish) {
        return;
    }
    let _ = WRITER_TURN.try_with(|turn| {
        turn.set(WriterTurnCount {
            now: (0, 0),
            ..turn.get()
        });
    });
}

/// The writer turn counts so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_writer_turn`, as it does statements.
pub(crate) fn writer_turn_so_far() -> Result<WriterTurnCount, impl std::error::Error> {
    WRITER_TURN.try_with(Cell::get)
}

/// Set the writer turn counts back to `counted`, from `writer_turn_so_far`.
pub(crate) fn restore_writer_turn<E>(counted: Result<WriterTurnCount, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = WRITER_TURN.try_with(|turn| turn.set(counted));
}

/// Keep the VM steps of the SQLite statement this thread just ran.
pub(crate) fn note_sqlite_steps(steps: i32) {
    SQLITE_STEPS.with(|kept| kept.set(u64::try_from(steps).unwrap_or(0)));
}

/// The VM steps of the SQLite statement this thread ran last.
pub(crate) fn taken_sqlite_steps() -> u64 {
    SQLITE_STEPS.with(|kept| kept.replace(0))
}

/// The statements counted so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_statements`: it runs only when a step ran slowly, so counting it would make a count depend on time.
pub(crate) fn statements_so_far() -> Result<usize, impl std::error::Error> {
    STATEMENTS.try_with(Cell::get)
}

/// Set the count back to `counted`, from `statements_so_far`; a task that doesn't count statements has nothing to set.
pub(crate) fn restore_statements<E>(counted: Result<usize, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = STATEMENTS.try_with(|count| {
        let since = count.get().saturating_sub(counted);
        count.set(counted);
        let _ = TURNS.try_with(|turns| {
            if let Some((_, statements)) = turns.borrow_mut().last_mut() {
                *statements = statements.saturating_sub(since);
            }
        });
    });
}

/// The rows counted so far, so a writer recording its own long hold can leave that bookkeeping out with `restore_rows`, as it does statements.
pub(crate) fn rows_so_far() -> Result<usize, impl std::error::Error> {
    ROWS.try_with(Cell::get)
}

/// Set the row count back to `counted`, from `rows_so_far`; a task that doesn't count rows has nothing to set.
pub(crate) fn restore_rows<E>(counted: Result<usize, E>) {
    let Ok(counted) = counted else {
        return;
    };
    let _ = ROWS.try_with(|count| count.set(counted));
}

/// Count `nodes` decoded definitions when the current task counts them.
pub(crate) fn count_decoded(nodes: usize) {
    let _ = DECODED.try_with(|count| count.set(count.get() + nodes));
}

/// Record one transaction when the current task records them.
pub(crate) fn note_transaction(mode: TransactionMode) {
    let _ = TRANSACTIONS.try_with(|begun| begun.borrow_mut().push(mode));
    let _ = TURNS.try_with(|turns| turns.borrow_mut().push((mode, 0)));
}

/// Record how long a committing writer held the lock when the current task records holds.
pub(crate) fn note_hold(held: Duration) {
    let _ = LONGEST_HOLD.try_with(|longest| longest.set(longest.get().max(held)));
}

/// Note this process's CPU time as a writer takes the lock, when the current task records holds' CPU time.
pub(crate) fn note_lock_taken() {
    let _ = HOLD_CPU.try_with(|cpu| cpu.set((process_cpu(), cpu.get().1)));
}

/// Record the CPU time this process used since the current task's writer took the lock, as it commits or is stopped.
pub(crate) fn note_hold_cpu() {
    let _ = HOLD_CPU.try_with(|cpu| {
        let (taken, most) = cpu.get();
        let used: Option<Duration> = taken.zip(process_cpu()).map(|(taken, now)| now - taken);
        cpu.set((None, most.max(used)));
    });
}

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
