//! Test-only counts of the store statements and transactions one task issues.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::store::models::TransactionMode;

tokio::task_local! {
    /// The statements issued so far by a task that counts them.
    pub(crate) static STATEMENTS: Cell<usize>;
    /// The transactions begun so far by a task that records them, in order, by mode.
    pub(crate) static TRANSACTIONS: RefCell<Vec<TransactionMode>>;
    /// The longest a writer of a task that records them held the writer lock before it committed.
    pub(crate) static LONGEST_HOLD: Cell<Duration>;
    /// The node definitions decoded so far for a task that counts them, outside the shared whole-snapshot decode.
    pub(crate) static DECODED: Cell<usize>;
    /// Each transaction begun so far by a task that records them, in order, by mode with the statements it issued.
    pub(crate) static TURNS: RefCell<Vec<(TransactionMode, usize)>>;
    /// The rows a task's statements returned so far, when it counts them.
    pub(crate) static ROWS: Cell<usize>;
}

/// Count one statement when the current task counts them, against its latest transaction when it records turns.
pub(crate) fn count_statement() {
    let _ = STATEMENTS.try_with(|count| count.set(count.get() + 1));
    let _ = TURNS.try_with(|turns| {
        if let Some((_, statements)) = turns.borrow_mut().last_mut() {
            *statements += 1;
        }
    });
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

/// Count the `rows` a statement returned when the current task counts them.
pub(crate) fn count_rows(rows: usize) {
    let _ = ROWS.try_with(|count| count.set(count.get() + rows));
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
