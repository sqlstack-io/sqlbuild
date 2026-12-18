//! SQLBuild's control-store pool sizing.

/// The connections a server's default pool adds for each worker its launchers may run at once.
pub(crate) const POOL_CONNECTIONS_PER_WORKER: u32 = 2;
