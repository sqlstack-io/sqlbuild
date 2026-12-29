use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use crate::test_types::{ServiceTestCase, TestControl};
use dagnet_api::releases::main::set_release_version::set_release_version;
use dagnet_api::tls::main::client_builder::client_builder;

pub(crate) fn isolated_binary(directory: &Path) -> std::path::PathBuf {
    let binary = directory.join(format!("sqb{}", std::env::consts::EXE_SUFFIX));
    // Do not open the executable for writing: concurrent process launches can inherit
    // the copy's writable descriptor until exec, making this launch fail with ETXTBSY.
    std::fs::hard_link(env!("CARGO_BIN_EXE_sqb"), &binary)
        .expect("link standalone binary without Python CLI");
    binary
}

pub(crate) fn start_control(arguments: &[&str]) -> TestControl {
    let directory = tempfile::tempdir().expect("isolated native control project");
    start_control_in(directory, arguments)
}

pub(crate) fn start_control_in(directory: tempfile::TempDir, arguments: &[&str]) -> TestControl {
    // The test's own clients act as locations and snapshot_files of the server's release.
    set_release_version(env!("CARGO_PKG_VERSION"));
    isolated_binary(directory.path());
    let stderr = directory.path().join("control.log");
    let child = spawn_control((directory.path(), &stderr), arguments);
    TestControl {
        child,
        directory,
        stderr,
    }
}

pub(crate) fn spawn_control(
    (directory, stderr): (&Path, &Path),
    arguments: &[&str],
) -> std::process::Child {
    Command::new(directory.join(format!("sqb{}", std::env::consts::EXE_SUFFIX)))
        .args(arguments)
        .current_dir(directory)
        .env("PATH", "")
        .env_remove("SQLBUILD_CONTROL_DATABASE_URL")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(stderr).expect("control stderr"))
        .spawn()
        .expect("start native control process")
}

pub(crate) async fn api_ready(control: &mut TestControl) -> String {
    let client = client_builder()
        .timeout(Duration::from_secs(1))
        .build()
        .expect("HTTP client");
    tokio::time::timeout(Duration::from_secs(10), async {
        for _ in 0..500 {
            assert!(
                control.child.try_wait().expect("child status").is_none(),
                "control process exited: {}",
                std::fs::read_to_string(&control.stderr).unwrap_or_default()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
            let log = std::fs::read_to_string(&control.stderr).expect("read control log");
            let Some(address) = log
                .lines()
                .find_map(|line| line.strip_prefix("Control API ready: "))
            else {
                continue;
            };
            let url = format!("http://{address}");
            let Ok(response) = client
                .get(format!("{url}/api/openapi.json"))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
            else {
                continue;
            };
            drop(response);
            return url;
        }
        panic!("native API exhausted readiness attempts");
    })
    .await
    .expect("native API becomes ready")
}

pub(crate) fn health_counts(control: &TestControl) -> Option<(i64, i64)> {
    let connection = rusqlite::Connection::open_with_flags(
        control.directory.path().join(".sqlbuild/control.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    connection
        .query_row(
            "SELECT (SELECT COUNT(*) FROM sqb_scheduler_lease), \
             (SELECT COUNT(*) FROM recall_events WHERE event_type='platform_heartbeat')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .ok()
}

pub(crate) async fn wait_for_health(
    control: &mut TestControl,
    case: &ServiceTestCase,
) -> (i64, i64) {
    tokio::time::timeout(Duration::from_secs(5), async {
        for _ in 0..250 {
            assert!(
                control.child.try_wait().expect("service status").is_none(),
                "service exited: {}",
                std::fs::read_to_string(&control.stderr).unwrap_or_default()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
            let Some(counts) = health_counts(control).filter(|(leaders, heartbeats)| {
                *leaders == case.expected_leaders && *heartbeats >= case.expected_heartbeats
            }) else {
                continue;
            };
            return counts;
        }
        panic!("control service exhausted health readiness attempts");
    })
    .await
    .expect("native control service publishes its health state")
}

#[cfg(unix)]
pub(crate) async fn terminate(control: &mut TestControl) {
    let status = Command::new("kill")
        .args(["-TERM", &control.child.id().to_string()])
        .status()
        .expect("send SIGTERM");
    assert!(status.success());
    let status = wait_for_exit(control).await;
    assert!(
        status.success(),
        "shutdown failed: {}",
        std::fs::read_to_string(&control.stderr).unwrap_or_default()
    );
    assert!(
        std::fs::read_to_string(&control.stderr)
            .expect("shutdown log")
            .ends_with("Control service stopped successfully\n")
    );
}

pub(crate) async fn wait_for_exit(control: &mut TestControl) -> ExitStatus {
    tokio::time::timeout(Duration::from_secs(5), async {
        for _ in 0..250 {
            let Some(exit) = control.child.try_wait().expect("control process exit") else {
                tokio::time::sleep(Duration::from_millis(20)).await;
                continue;
            };
            return exit;
        }
        panic!("control process exhausted shutdown attempts");
    })
    .await
    .expect("control process exits promptly")
}

/// The schema version this build's control store records: the number of the history migration that hands the store over to its components, which version themselves after it.
pub(crate) fn latest_store_version() -> u32 {
    let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sqlbuild-orchestration/src/store_migrations/sql");
    std::fs::read_dir(&migrations)
        .expect("the store migrations")
        .find_map(|entry| {
            let name = entry.expect("a store migration").file_name();
            let name = name.to_string_lossy();
            name.strip_suffix("_schema_components.sqlite.sql")?
                .parse::<u32>()
                .ok()
        })
        .expect("the history migration that hands the store over to its components")
}

/// A new, empty PostgreSQL database on the test server: the admin pool, its name and its URL.
pub(crate) async fn isolated_postgres_database() -> (sqlx_postgres::PgPool, String, String) {
    let url = std::env::var("SQLBUILD_TEST_CONTROL_POSTGRES_URL").expect(
        "PostgreSQL integration requires the disposable database harness; run make test-native",
    );
    let admin = sqlx_postgres::PgPool::connect(&url)
        .await
        .expect("connect to test PostgreSQL");
    let name = format!("sqb_cli_{}", uuid::Uuid::now_v7().simple());
    sqlx_core::query::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .expect("create isolated test database");
    let mut isolated = reqwest::Url::parse(&url).expect("test PostgreSQL URL");
    isolated.set_path(&name);
    (admin, name, isolated.to_string())
}

/// Run `statements` on the PostgreSQL database at `url`.
pub(crate) async fn run_postgres(url: &str, statements: &[&str]) {
    let pool = sqlx_postgres::PgPool::connect(url)
        .await
        .expect("connect to isolated test database");
    for statement in statements {
        sqlx_core::query::query(statement)
            .execute(&pool)
            .await
            .expect("run test statement");
    }
    pool.close().await;
}

/// Remove a database `isolated_postgres_database` made.
pub(crate) async fn drop_postgres_database(admin: sqlx_postgres::PgPool, name: &str) {
    sqlx_core::query::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&admin)
        .await
        .expect("remove isolated test database");
    admin.close().await;
}
