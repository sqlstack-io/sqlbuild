//! Open a control database for a host, with the resolution its transactions' changes get at commit.

use crate::store::_helpers::open_sqlite::{open_sqlite, sqlite_path};
use crate::store::_helpers::postgres_pool::postgres_pool;
use crate::store::constants::POOL_CONNECTIONS;
use crate::store::errors::ControlError;
use crate::store::models::{ControlStore, PostgresStore};
use crate::store::types::ResolveChanges;

/// Open PostgreSQL by URL, or SQLite by an explicit filesystem path, with `resolve` installed; every pooled PostgreSQL session is held to the server's limits.
pub(crate) async fn open_store_with(
    url: &str,
    resolve: ResolveChanges,
) -> Result<ControlStore, ControlError> {
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        return Ok(ControlStore::Postgres(PostgresStore {
            pool: postgres_pool(url, POOL_CONNECTIONS).await?,
            resolve,
        }));
    }
    let path = sqlite_path(url)?;
    tokio::task::spawn_blocking(move || open_sqlite(path, resolve)).await?
}
