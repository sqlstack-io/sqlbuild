//! Subscribe to a store's committed changes: SQLite shares an in-process channel; PostgreSQL listens across independent server replicas.

use tokio::sync::broadcast;

use crate::store::_helpers::change_channels::sqlite_channel;
use crate::store::_helpers::listen_changes::listen_changes;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// The channel subscribers hear `M` messages on, and for PostgreSQL the listener `relay_changes` feeds it from.
pub async fn subscribe_changes<M: Clone + Send + 'static>(
    store: &ControlStore,
) -> Result<(broadcast::Sender<M>, Option<sqlx_postgres::PgListener>), ControlError> {
    match store {
        ControlStore::Sqlite(sqlite) => {
            let path = sqlite.path.clone();
            Ok((
                tokio::task::spawn_blocking(move || sqlite_channel(&path)).await??,
                None,
            ))
        }
        ControlStore::Postgres(pool) => {
            let listener = listen_changes((pool, pool.host.prefix)).await?;
            let (sender, _) = broadcast::channel(256);
            Ok((sender, Some(listener)))
        }
    }
}
