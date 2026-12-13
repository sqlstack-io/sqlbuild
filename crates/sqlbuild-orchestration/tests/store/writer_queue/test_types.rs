//! Cases for writers that queue for the control database's writer lock.

use crate::store::tests::store_test_types::Backend;

#[derive(Debug)]
pub(super) struct WriterQueueTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Writers waiting behind the one holding the lock; more than the pool's 10 connections.
    pub(super) waiting_writers: usize,
    /// Whether a read got a connection within 5 seconds, and whether every waiting writer committed once the lock was free.
    pub(super) expected_outcome: (bool, bool),
}

/// A writer serving an API route while it holds the writer lock.
#[derive(Debug)]
pub(super) struct WriterHolderTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// The route template the holding writer serves.
    pub(super) route: &'static str,
    /// The operation reported holding the lock, the control database's writer-hold detail once that hold passes the progress interval, the detail before it does, and whether a holder is still reported after the commit.
    pub(super) expected_outcome: (Option<String>, Option<String>, Option<String>, bool),
}

/// A writer that has this process's turn while another process holds the database's writer lock.
#[derive(Debug)]
pub(super) struct WriterWaitingForLockTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Whether a holder is reported while the writer waits for the other process's lock, and once it has taken it.
    pub(super) expected_outcome: (bool, bool),
}

/// An API request whose writer turns queue behind another writer, with the slow-request line it logs.
#[derive(Debug)]
pub(super) struct WriterWaitTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// How long the other writer holds the lock after the request asks for its first turn.
    pub(super) held: std::time::Duration,
    /// The request's turns, and whether its total wait and its longest wait each cover the hold while its second, free turn adds less than the hold.
    pub(super) expected_outcome: (u64, bool, bool, bool),
}
