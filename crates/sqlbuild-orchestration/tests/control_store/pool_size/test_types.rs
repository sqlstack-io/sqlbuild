//! Cases for the size of a server's control database pool.

use crate::control_store::models::ControlPool;

#[derive(Debug)]
pub(super) struct ControlPoolTestCase {
    pub(super) description: &'static str,
    /// `[server] database_connections`, and the workers the launchers may run at once.
    pub(super) configured: (Option<u32>, usize),
    pub(super) expected_pool: ControlPool,
}

#[derive(Debug)]
pub(super) struct OpenPoolTestCase {
    pub(super) description: &'static str,
    /// The pool asked for, given the connections the database leaves clients that aren't superusers.
    pub(super) pool: fn(u32) -> ControlPool,
    /// The opened pool's size, or the error that refused it, given the same available connections.
    pub(super) expected_outcome: fn(u32) -> Result<u32, String>,
}
