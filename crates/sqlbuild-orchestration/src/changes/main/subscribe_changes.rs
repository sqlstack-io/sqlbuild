//! SQLite shares an in-process channel; PostgreSQL listens across independent server replicas.

use tokio::sync::broadcast;

use crate::changes::_helpers::resolution::sqlite_changes;
use crate::changes::models::ChangeMessage;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::listen_changes::listen_changes;
use dagnet_store::store::models::ControlStore;

pub(crate) async fn subscribe_changes(
    store: &ControlStore,
) -> Result<
    (
        broadcast::Sender<ChangeMessage>,
        Option<sqlx_postgres::PgListener>,
    ),
    ControlError,
> {
    match store {
        ControlStore::Sqlite(path) => {
            let path = path.clone();
            Ok((
                tokio::task::spawn_blocking(move || sqlite_changes(&path)).await??,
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
