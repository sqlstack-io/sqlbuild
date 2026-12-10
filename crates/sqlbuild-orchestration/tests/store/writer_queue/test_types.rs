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
