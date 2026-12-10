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
}

/// Count one statement when the current task counts them.
pub(crate) fn count_statement() {
    let _ = STATEMENTS.try_with(|count| count.set(count.get() + 1));
}

/// Record one transaction when the current task records them.
pub(crate) fn note_transaction(mode: TransactionMode) {
    let _ = TRANSACTIONS.try_with(|begun| begun.borrow_mut().push(mode));
}

/// Record how long a committing writer held the lock when the current task records holds.
pub(crate) fn note_hold(held: Duration) {
    let _ = LONGEST_HOLD.try_with(|longest| longest.set(longest.get().max(held)));
}
