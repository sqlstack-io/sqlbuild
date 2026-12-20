//! Open a control database without Python or warehouse connections.

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::open_store_with::open_store_with;
use dagnet_store::store::models::ControlStore;

/// Open PostgreSQL by URL, or SQLite by an explicit filesystem path, resolving changes as SQLBuild does; every pooled PostgreSQL session is held to the server's limits.
pub async fn open_store(url: &str) -> Result<ControlStore, ControlError> {
    open_store_with(url, SQLBUILD_STORE_HOST).await
}
