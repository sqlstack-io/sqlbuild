use crate::health::tests::test_types::CodedError;
use dagnet_store::causes::models::ControlTarget;
use dagnet_store::store::errors::ControlError;

/// The control database the tests' sentences name.
pub(crate) fn target() -> ControlTarget {
    ControlTarget {
        host: Some("db.internal".into()),
        port: Some(5432),
        user: Some("sqb".into()),
        connections: 10,
        wait_seconds: 30,
    }
}

pub(crate) fn coded(code: &'static str, message: &'static str) -> ControlError {
    ControlError::Database(sqlx_core::Error::Database(Box::new(CodedError {
        code,
        message,
    })))
}

/// A read PostgreSQL stopped at its statement limit, as `query` returns it.
pub(crate) fn read_timed_out() -> ControlError {
    ControlError::ReadTimedOut(sqlx_core::Error::Database(Box::new(CodedError {
        code: "57014",
        message: "canceling statement due to statement timeout",
    })))
}

pub(crate) fn io(kind: std::io::ErrorKind, message: &'static str) -> ControlError {
    ControlError::Database(sqlx_core::Error::Io(std::io::Error::new(kind, message)))
}

pub(crate) fn sqlite_busy() -> ControlError {
    ControlError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
        Some("database is locked".into()),
    ))
}

pub(crate) const DNS: &str = "Can't reach the control database: db.internal doesn't resolve (DNS)";

/// Record a failure to resolve the control database's host at `at`.
pub(crate) fn unresolved(
    health: &dagnet_server::health::models::ServerHealth,
    at: chrono::DateTime<chrono::Utc>,
) {
    let error = io(
        std::io::ErrorKind::Other,
        "failed to lookup address information: Name or service not known",
    );
    let cause =
        dagnet_store::causes::main::control_cause::control_cause(&error, (&target(), false))
            .expect("a database cause");
    health.control_failed(&cause, (at, None));
}

/// Two active locations: one that reported 20 seconds ago, one silent for 20 minutes.
pub(crate) fn locations(
    health: &dagnet_server::health::models::ServerHealth,
    at: chrono::DateTime<chrono::Utc>,
) {
    health.locations_seen(vec![
        dagnet_server::health::models::StoredLocationReport {
            location_id: uuid::Uuid::from_u128(1),
            name: "orders".into(),
            last_seen_at: Some(at - chrono::TimeDelta::seconds(20)),
        },
        dagnet_server::health::models::StoredLocationReport {
            location_id: uuid::Uuid::from_u128(2),
            name: "finance".into(),
            last_seen_at: Some(at - chrono::TimeDelta::minutes(20)),
        },
    ]);
}

tokio::task_local! {
    /// The server log lines the current test task has written, while it collects them.
    static SERVER_LOG: std::cell::RefCell<Vec<String>>;
}

/// Keep `line` when the current task collects server log lines.
pub(crate) fn note_server_log(line: &str) {
    let _ = SERVER_LOG.try_with(|lines| lines.borrow_mut().push(line.to_owned()));
}

/// What `future` returns, with the server log lines it wrote in its own task.
pub(crate) async fn with_server_log<T>(
    future: impl std::future::Future<Output = T>,
) -> (T, Vec<String>) {
    SERVER_LOG
        .scope(std::cell::RefCell::new(Vec::new()), async {
            let value = future.await;
            (value, SERVER_LOG.with(|lines| lines.take()))
        })
        .await
}
