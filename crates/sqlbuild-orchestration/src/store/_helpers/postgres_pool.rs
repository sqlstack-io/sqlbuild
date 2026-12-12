//! A PostgreSQL pool held to the server's session limits, how long it waits for an answer, the URL it follows in a file, and the connections its database allows a server.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use sqlx_core::connection::Connection as _;

use crate::health::constants::LOGIN_REJECTED_CODES;
use crate::store::constants::{
    ANSWER_MARGIN, AVAILABLE_CONNECTIONS_SQL, IDLE_IN_TRANSACTION_TIMEOUT,
    LONG_TRANSACTION_TIMEOUT, POOL_WAIT_SECONDS, STATEMENT_TIMEOUT, URL_FILE_REREAD_INTERVAL,
};
use crate::store::errors::ControlError;
use crate::store::models::{DedicatedSession, TransactionMode};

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

/// `request`'s result, or an unreachable-database error once it hasn't answered within `limit`. The request is boxed here, so the futures of the many store calls that wrap their statements this way stay small instead of each nesting the whole request.
pub(crate) fn within<T, E: Into<ControlError>>(
    limit: Duration,
    request: impl Future<Output = Result<T, E>>,
) -> impl Future<Output = Result<T, ControlError>> {
    #[cfg(test)]
    let limit = crate::store::tests::answer_deadline_helpers::answer_deadline().unwrap_or(limit);
    let request = Box::pin(request);
    async move {
        match tokio::time::timeout(limit, request).await {
            Ok(result) => result.map_err(Into::into),
            Err(_) => Err(ControlError::Database(sqlx_core::Error::Io(
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "the control database didn't answer within {}ms",
                        limit.as_millis()
                    ),
                ),
            ))),
        }
    }
}

/// The longest a statement in a `mode` transaction waits for an answer: the limit PostgreSQL holds it to, plus time for PostgreSQL's own cancel to arrive.
pub(crate) fn answer_deadline(mode: TransactionMode) -> Duration {
    let limit = match mode {
        TransactionMode::Migrate | TransactionMode::Publish => LONG_TRANSACTION_TIMEOUT,
        TransactionMode::Read | TransactionMode::Write => STATEMENT_TIMEOUT,
    };
    limit + ANSWER_MARGIN
}

/// Whether `error` says the session's connection broke or stopped answering, so nothing more can be sent on it.
pub(crate) fn connection_lost(error: &ControlError) -> bool {
    matches!(error, ControlError::Database(sqlx_core::Error::Io(_)))
}

/// A pool whose URL came from `path`, and the URL it last read there.
struct UrlFile {
    pool: sqlx_postgres::PgPool,
    path: PathBuf,
    state: tokio::sync::Mutex<UrlFileState>,
}

struct UrlFileState {
    url: String,
    read_at: Option<Instant>,
}

/// This process's pools that follow a URL file.
fn url_files() -> std::sync::MutexGuard<'static, Vec<Arc<UrlFile>>> {
    static URL_FILES: OnceLock<Mutex<Vec<Arc<UrlFile>>>> = OnceLock::new();
    URL_FILES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Read `pool`'s URL from `path` again whenever the database rejects its login.
pub(crate) fn watch(pool: &sqlx_postgres::PgPool, (path, url): (&Path, &str)) {
    url_files().push(Arc::new(UrlFile {
        pool: pool.clone(),
        path: path.to_path_buf(),
        state: tokio::sync::Mutex::new(UrlFileState {
            url: url.to_owned(),
            read_at: None,
        }),
    }));
}

/// Whether `error` is PostgreSQL rejecting the login.
pub(crate) fn login_rejected(error: &ControlError) -> bool {
    let ControlError::Database(sqlx_core::Error::Database(error)) = error else {
        return false;
    };
    error
        .code()
        .is_some_and(|code| LOGIN_REJECTED_CODES.contains(&code.as_ref()))
}

/// Whether `pool` now connects with other options than `rejected`, the ones in use when its login was rejected: another caller swapped them already, or the pool's URL file holds a new URL, which then replaces them. Callers wait for each other, and the file is read at most once per interval, so many rejected logins read it once and swap the pool once; connections already open keep working.
pub(crate) async fn refreshed_url(
    pool: &sqlx_postgres::PgPool,
    rejected: &Arc<sqlx_postgres::PgConnectOptions>,
) -> bool {
    let Some(file) = url_files()
        .iter()
        .find(|file| Arc::ptr_eq(&file.pool.connect_options(), &pool.connect_options()))
        .cloned()
    else {
        return false;
    };
    let mut state = file.state.lock().await;
    if !Arc::ptr_eq(&pool.connect_options(), rejected) {
        return true;
    }
    if state
        .read_at
        .is_some_and(|read_at| read_at.elapsed() < URL_FILE_REREAD_INTERVAL)
    {
        return false;
    }
    state.read_at = Some(Instant::now());
    let url = match read_url_file(&file.path) {
        Ok(url) => url,
        Err(error) => {
            eprintln!("The control database rejected the login, and {error}");
            return false;
        }
    };
    if url == state.url {
        return false;
    }
    let Ok(options) = url.parse::<sqlx_postgres::PgConnectOptions>() else {
        eprintln!(
            "The control database rejected the login, and {} doesn't hold a PostgreSQL URL",
            file.path.display()
        );
        return false;
    };
    pool.set_connect_options(options);
    state.url = url;
    eprintln!(
        "The control database rejected the login; new connections use the URL now in {}",
        file.path.display()
    );
    true
}

/// The URL in the file at `path`, without one trailing newline; an unreadable or empty file is an error naming the file, never its contents.
pub(crate) fn read_url_file(path: &Path) -> Result<String, ControlError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        ControlError::Invalid(format!(
            "couldn't read the control database URL from {}: {error}",
            path.display()
        ))
    })?;
    let url = text.strip_suffix('\n').map_or(text.as_str(), |line| {
        line.strip_suffix('\r').unwrap_or(line)
    });
    if url.trim().is_empty() {
        return Err(ControlError::Invalid(format!(
            "the control database URL file {} is empty",
            path.display()
        )));
    }
    Ok(url.to_owned())
}
