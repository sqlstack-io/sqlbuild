use crate::health::_helpers::maintenance_connection::maintenance_connection;
use crate::health::constants::{
    SQLITE_AUTO_VACUUM_INCREMENTAL, SQLITE_RECLAIM_FREE_SHARE, SQLITE_RECLAIM_MIN_FREE_PAGES,
    SQLITE_RECLAIM_STEP_PAGES,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Return a SQLite store's free pages to the disk after pruning; returns whether pages were freed.
pub async fn reclaim_sqlite_space(store: &ControlStore) -> Result<bool, ControlError> {
    let ControlStore::Sqlite(path) = store else {
        return Ok(false);
    };
    let path = path.clone();
    tokio::task::spawn_blocking(move || {
        let connection = maintenance_connection(path)?;
        let pragma = |name: &str| -> rusqlite::Result<i64> {
            connection.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
        };
        let free = pragma("freelist_count")?;
        if free == 0 {
            return Ok(false);
        }
        if pragma("auto_vacuum")? == SQLITE_AUTO_VACUUM_INCREMENTAL {
            let mut vacuum = connection.prepare(&format!(
                "PRAGMA incremental_vacuum({SQLITE_RECLAIM_STEP_PAGES})"
            ))?;
            let mut steps = vacuum.raw_query();
            while steps.next()?.is_some() {}
            return Ok(true);
        }
        let pages = pragma("page_count")?;
        if free < SQLITE_RECLAIM_MIN_FREE_PAGES
            || (free as f64) < (pages as f64) * SQLITE_RECLAIM_FREE_SHARE
        {
            return Ok(false);
        }
        connection.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; VACUUM")?;
        Ok(true)
    })
    .await?
}
