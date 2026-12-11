//! Test-only counts of the store statements and transactions one task issues.

use std::cell::{Cell, RefCell};

use crate::store::models::TransactionMode;

tokio::task_local! {
    /// The statements issued so far by a task that counts them.
    pub(crate) static STATEMENTS: Cell<usize>;
    /// The transactions begun so far by a task that records them, in order, by mode.
    pub(crate) static TRANSACTIONS: RefCell<Vec<TransactionMode>>;
}

/// Count one statement when the current task counts them.
pub(crate) fn count_statement() {
    let _ = STATEMENTS.try_with(|count| count.set(count.get() + 1));
}

/// `bookkeeping`, with the statements it issues left out of the current task's count: a writer recording its own long hold issues them only when a step ran slowly, so counting them would make a count depend on time. A task that doesn't count statements just runs it.
pub(crate) async fn uncounted<T>(bookkeeping: impl std::future::Future<Output = T>) -> T {
    let Ok(before) = STATEMENTS.try_with(Cell::get) else {
        return bookkeeping.await;
    };
    let value = bookkeeping.await;
    let _ = STATEMENTS.try_with(|count| count.set(before));
    value
}

/// Record one transaction when the current task records them.
pub(crate) fn note_transaction(mode: TransactionMode) {
    let _ = TRANSACTIONS.try_with(|begun| begun.borrow_mut().push(mode));
}
