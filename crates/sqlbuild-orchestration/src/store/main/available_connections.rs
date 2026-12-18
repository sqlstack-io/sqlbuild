//! How many connections a PostgreSQL database leaves to a server's pool.

use std::time::Duration;

use crate::store::constants::{AVAILABLE_CONNECTIONS_SQL, POOL_WAIT_SECONDS};
use crate::store::errors::ControlError;

/// The database's `max_connections`, and how many of them it leaves to clients that aren't superusers, read through a one-connection pool that waits and retries like the server's own and is closed at once.
pub(crate) async fn available_connections(url: &str) -> Result<(u32, u32), ControlError> {
    let probe = sqlx_postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(POOL_WAIT_SECONDS))
        .connect(url)
        .await?;
    let read: Result<(i32, i32), sqlx_core::Error> =
        sqlx_core::query_as::query_as(AVAILABLE_CONNECTIONS_SQL)
            .fetch_one(&probe)
            .await;
    probe.close().await;
    let (most, available) = read?;
    Ok((
        u32::try_from(most).unwrap_or_default(),
        u32::try_from(available).unwrap_or_default(),
    ))
}
