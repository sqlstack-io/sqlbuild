//! Open a PostgreSQL store with a pool of a size its host chose.

use crate::store::_helpers::postgres_pool::postgres_pool;
use crate::store::errors::ControlError;
use crate::store::models::{ControlStore, PostgresStore, StoreHost};

/// Open the PostgreSQL store at `url` with `connections` pooled sessions and `host`'s hooks installed; every pooled session is held to the server's limits.
pub(crate) async fn open_postgres_store(
    url: &str,
    (connections, host): (u32, StoreHost),
) -> Result<ControlStore, ControlError> {
    Ok(ControlStore::Postgres(PostgresStore {
        pool: postgres_pool(url, connections).await?,
        host,
    }))
}
