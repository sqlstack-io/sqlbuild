//! How large a SQLBuild server's control-store pool is.

/// The connections a server's PostgreSQL pool may open, and whether its installation set them in `server.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlPool {
    pub connections: u32,
    pub configured: bool,
}

impl ControlPool {
    /// The size `configured` in `server.toml`, or else 10 connections plus 2 for each of the `workers` the server's launchers may run at once.
    #[must_use]
    pub fn for_server(configured: Option<std::num::NonZeroU32>, workers: usize) -> Self {
        match configured {
            Some(connections) => Self {
                connections: connections.get(),
                configured: true,
            },
            None => Self {
                connections: dagnet_store::store::constants::POOL_CONNECTIONS.saturating_add(
                    crate::control_store::constants::POOL_CONNECTIONS_PER_WORKER
                        .saturating_mul(u32::try_from(workers).unwrap_or(u32::MAX)),
                ),
                configured: false,
            },
        }
    }
}
