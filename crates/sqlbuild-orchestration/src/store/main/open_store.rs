//! Open a control database without Python or warehouse connections.

use crate::store::_helpers::open_sqlite::{open_sqlite, sqlite_path};
use crate::store::_helpers::postgres_pool::postgres_pool;
use crate::store::constants::POOL_CONNECTIONS;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Open PostgreSQL by URL, or SQLite by an explicit filesystem path; every pooled PostgreSQL session is held to the server's limits.
pub async fn open_store(url: &str) -> Result<ControlStore, ControlError> {
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        return Ok(ControlStore::Postgres(
            postgres_pool(url, POOL_CONNECTIONS).await?,
        ));
    }
    let path = sqlite_path(url)?;
    tokio::task::spawn_blocking(move || open_sqlite(path)).await?
}
