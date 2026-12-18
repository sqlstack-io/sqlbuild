//! Open a server's control database with the pool its installation sized.

use crate::changes::main::resolve_changes::resolve_changes;
use crate::store::_helpers::postgres_pool::{available_connections, postgres_pool};
use crate::store::errors::ControlError;
use crate::store::main::open_store::open_store;
use crate::store::models::{ControlPool, ControlStore, PostgresStore};

/// Open the store at `url` with `pool`'s connections; a size the installation set must fit the connections the database leaves to the server, and a derived one is lowered to fit. A SQLite store has no pool.
pub async fn open_server_store(url: &str, pool: ControlPool) -> Result<ControlStore, ControlError> {
    if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
        return open_store(url).await;
    }
    let (most, available) = available_connections(url).await?;
    if pool.configured && pool.connections > available {
        return Err(ControlError::Invalid(format!(
            "[server] database_connections is {}, but the control database allows {available} \
             connections (max_connections {most}, less those reserved for superusers); lower \
             database_connections or raise max_connections",
            pool.connections
        )));
    }
    let connections: u32 = pool.connections.min(available).max(1);
    Ok(ControlStore::Postgres(PostgresStore {
        pool: postgres_pool(url, connections).await?,
        resolve: resolve_changes,
    }))
}
