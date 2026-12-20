//! Cases for removing a test store's PostgreSQL database.

#[derive(Debug)]
pub(super) struct TeardownTestCase {
    pub(super) description: &'static str,
    /// Change listeners left connected through cleanup, as a stopped API's relay leaves its own.
    pub(super) open_listeners: usize,
    /// Databases with the store's name that remain after cleanup.
    pub(super) expected_remaining: i64,
}
