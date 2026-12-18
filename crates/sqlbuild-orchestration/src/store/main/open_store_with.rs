//! Open a control database for a host, with the resolution its transactions' changes get at commit.

use crate::store::_helpers::open_sqlite::{open_sqlite, sqlite_path};
use crate::store::constants::POOL_CONNECTIONS;
use crate::store::errors::ControlError;
use crate::store::main::open_postgres_store::open_postgres_store;
use crate::store::models::{ControlStore, StoreHost};

/// Open PostgreSQL by URL, or SQLite by an explicit filesystem path, with `host`'s hooks installed; every pooled PostgreSQL session is held to the server's limits.
pub(crate) async fn open_store_with(
    url: &str,
    host: StoreHost,
) -> Result<ControlStore, ControlError> {
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        return open_postgres_store(url, (POOL_CONNECTIONS, host)).await;
    }
    let path = sqlite_path(url)?;
    tokio::task::spawn_blocking(move || open_sqlite(path, host)).await?
}
