//! Open a server's control database with the pool its installation sized.

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlPool, ControlStore};

/// Open the store at `url` with `pool`'s connections; a size the installation set must fit the connections the database leaves to the server, and a derived one is lowered to fit. A SQLite store has no pool.
pub async fn open_server_store(url: &str, pool: ControlPool) -> Result<ControlStore, ControlError> {
    dagnet_store::store::main::open_server_store::open_server_store(
        url,
        (pool, SQLBUILD_STORE_HOST),
    )
    .await
}
