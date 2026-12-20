//! Open a server's control database with the pool its installation sized.

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::main::open_store::open_store;
use crate::control_store::models::ControlPool;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::available_connections::available_connections;
use dagnet_store::store::main::open_postgres_store::open_postgres_store;
use dagnet_store::store::models::ControlStore;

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
    open_postgres_store(url, (connections, SQLBUILD_STORE_HOST)).await
}
