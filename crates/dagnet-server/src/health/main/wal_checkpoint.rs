use crate::health::_helpers::maintenance_connection::maintenance_connection;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Copy the WAL into the database and truncate it, or leave it for the next pass if readers stay.
pub async fn wal_checkpoint(store: &ControlStore) -> Result<(), ControlError> {
    let ControlStore::Sqlite(path) = store else {
        return Ok(());
    };
    let path = path.clone();
    tokio::task::spawn_blocking(move || {
        let connection = maintenance_connection(path)?;
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    })
    .await?
}
