//! A PostgreSQL pool held to the server's session limits, and the connections its database allows a server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use sqlx_core::connection::Connection as _;

use crate::store::constants::{
    AVAILABLE_CONNECTIONS_SQL, IDLE_IN_TRANSACTION_TIMEOUT, POOL_WAIT_SECONDS, STATEMENT_TIMEOUT,
};
use crate::store::errors::ControlError;
use crate::store::models::DedicatedSession;

/// A pool of up to `connections` sessions at `url`, each held to the server's limits.
pub(crate) async fn postgres_pool(
    url: &str,
    connections: u32,
) -> Result<sqlx_postgres::PgPool, ControlError> {
    Ok(sqlx_postgres::PgPoolOptions::new()
        .max_connections(connections)
        .acquire_timeout(Duration::from_secs(POOL_WAIT_SECONDS))
        .after_connect(|connection, _| Box::pin(set_session_limits(connection)))
        .connect(url)
        .await?)
}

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

/// Hold a new session to the statement and idle-in-transaction limits, so a stuck task never keeps a statement running or a transaction open.
async fn set_session_limits(
    connection: &mut sqlx_postgres::PgConnection,
) -> Result<(), sqlx_core::Error> {
    for (setting, limit) in [
        ("statement_timeout", STATEMENT_TIMEOUT),
        (
            "idle_in_transaction_session_timeout",
            IDLE_IN_TRANSACTION_TIMEOUT,
        ),
    ] {
        let statement = format!("SET {setting} = {}", limit.as_millis());
        sqlx_core::query::query(&statement)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

/// This process's session for `purpose` on `pool`'s database, shared by every store handle on that database; it opens on first use.
pub(crate) fn dedicated_session(
    pool: &sqlx_postgres::PgPool,
    (purpose, limit): (&'static str, Duration),
) -> DedicatedSession {
    static SESSIONS: OnceLock<Mutex<HashMap<String, DedicatedSession>>> = OnceLock::new();
    let options = pool.connect_options();
    let key: String = format!(
        "{purpose}@{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or(options.get_username())
    );
    SESSIONS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(key)
        .or_insert_with(|| DedicatedSession {
            pool: pool.clone(),
            limit,
            session: Arc::default(),
        })
        .clone()
}

/// A new session to `pool`'s database, with the pool's options, whose statements end after `limit` and whose lock waits end sooner, so a row another session holds fails as lock-not-available, which callers retry, rather than as a cancelled statement.
pub(crate) async fn open_dedicated_session(
    pool: &sqlx_postgres::PgPool,
    limit: Duration,
) -> Result<sqlx_postgres::PgConnection, ControlError> {
    let mut connection = sqlx_postgres::PgConnection::connect_with(&pool.connect_options()).await?;
    for (setting, limit) in [
        ("statement_timeout", limit),
        ("lock_timeout", limit - limit / 5),
    ] {
        let statement = format!("SET {setting} = {}", limit.as_millis());
        sqlx_core::query::query(&statement)
            .execute(&mut connection)
            .await?;
    }
    Ok(connection)
}
