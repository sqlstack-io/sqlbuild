//! Real-database setup shared by storage, scheduling, and queue contracts.

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use dagnet_store::store::main::open_store_with::open_store_with;
use dagnet_store::store::models::{
    Connection, ControlStore, ControlTransaction, PostgresSession, StoreHost, TransactionMode,
};
use dagnet_store::store::testing::{database_clock, holding, writer_fault};
use uuid::Uuid;

use crate::control_store::tests::store_test_types::{Backend, TestStore};

/// Set in the child process that runs one test alone, so no other test shares its process-wide caches and counts.
const OWN_PROCESS_CHILD: &str = "SQLBUILD_TEST_OWN_PROCESS_CHILD";
/// Marks the child's measurement on its standard output.
const MEASUREMENT_MARKER: &str = "own-process-measurement: ";

/// Refresh planner statistics on a seeded fixture table before opening the read under test.
pub(crate) async fn analyze_fixture(store: &ControlStore, table: &str) {
    let sql = format!("ANALYZE {table}");
    let ControlStore::Postgres(postgres) = store else {
        let ControlStore::Sqlite(sqlite) = store else {
            unreachable!()
        };
        let path = sqlite.path.clone();
        tokio::task::spawn_blocking(move || rusqlite::Connection::open(path)?.execute_batch(&sql))
            .await
            .expect("join statistics setup")
            .expect("SQLite statistics");
        return;
    };
    sqlx_core::query::query(&sql)
        .execute(&postgres.pool)
        .await
        .expect("PostgreSQL statistics");
}

/// Hand a stalled session to the ordinary commit or abandonment path once the injected delay ends.
pub(crate) async fn stalled_publication(
    store: &ControlStore,
    delay: std::time::Duration,
) -> ControlTransaction {
    let connection = writer_fault(store).await;
    let now = database_clock().expect("fixture clock");
    let taken = std::time::Instant::now();
    tokio::time::sleep(delay).await;
    connection
        .turn()
        .expect("writer gate")
        .holder
        .locked
        .set(std::time::Instant::now())
        .expect("start release");
    let transaction = ControlTransaction {
        connection: Some(connection),
        store: store.clone(),
        now,
        mode: TransactionMode::Publish,
        changes: Default::default(),
        seen_hold: Default::default(),
    };
    holding(transaction, taken)
}

/// Inject contention at the PostgreSQL session layer without opening a control write operation.
pub(crate) async fn hold_writer(store: &ControlStore) -> PostgresSession {
    let Connection::Postgres(session) = writer_fault(store).await else {
        panic!("expected a PostgreSQL session");
    };
    session
        .turn
        .as_ref()
        .expect("writer gate")
        .holder
        .locked
        .set(std::time::Instant::now())
        .expect("report the fault to health");
    session
}

/// Release the injected locks before returning the gate to waiting writers.
pub(crate) async fn release_writer(mut session: PostgresSession) {
    session
        .transaction
        .take()
        .expect("transaction")
        .commit()
        .await
        .expect("release locks");
}

/// `measure` run in a child process running only `test`, a test's full path, so no other test touches the process-wide state it measures; `None` without PostgreSQL. The child runs `measure` itself and prints its result for the parent. The calling test must have exactly one case, because the parent reads the child's first result.
pub(crate) fn in_own_process<T: serde::Serialize + serde::de::DeserializeOwned>(
    test: &str,
    measure: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let None = std::env::var_os(OWN_PROCESS_CHILD) else {
        let measured = measure()?;
        println!(
            "{MEASUREMENT_MARKER}{}",
            serde_json::to_string(&measured).expect("measurement JSON")
        );
        return Some(measured);
    };
    std::env::var_os("SQLBUILD_TEST_CONTROL_POSTGRES_URL")?;
    let name = test.split_once("::").map_or(test, |(_, path)| path);
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([name, "--exact", "--nocapture", "--test-threads", "1"])
        .env(OWN_PROCESS_CHILD, "1")
        .output()
        .expect("run the measurement alone");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the measurement failed: {stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = stdout
        .lines()
        .find_map(|line| {
            line.split_once(MEASUREMENT_MARKER)
                .map(|(_, measured)| measured)
        })
        .expect("the child reports its measurement");
    Some(serde_json::from_str(line).expect("measurement"))
}

/// The stack a store test's future is polled on, on the test's own thread. An unoptimised build gives scheduler steps poll frames of up to about 200 KiB each, so the deepest test paths need about 1.5 MiB, close to a test thread's 2 MiB.
const TEST_STACK_BYTES: usize = 8 * 1024 * 1024;

/// `future` on a runtime of its own. Boxed first, so a large test future is not copied into each frame below it, which overflows the test thread's stack in an unoptimised build.
pub(crate) fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    block_on(Box::pin(future))
}

/// `future` polled on a stack of `TEST_STACK_BYTES`.
fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    stacker::grow(TEST_STACK_BYTES, || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("create control-store test runtime")
            .block_on(future)
    })
}

/// `future`'s result, with the statements and SQLite VM steps of the costliest writer turn it ran; PostgreSQL counts no steps.
pub(crate) async fn costliest_writer_turn<T>(
    future: impl std::future::Future<Output = T>,
) -> (T, (usize, u64)) {
    let counted = async {
        let value = Box::pin(future).await;
        let most = dagnet_store::store::testing::WRITER_TURN
            .with(std::cell::Cell::get)
            .most;
        (value, most)
    };
    dagnet_store::store::testing::WRITER_TURN
        .scope(std::cell::Cell::new(Default::default()), counted)
        .await
}

pub(crate) async fn open_test_store(backend: Backend) -> Option<TestStore> {
    open_test_store_with(backend, SQLBUILD_STORE_HOST).await
}

/// An isolated `backend` store opened with `host`, such as one that never stops a writer over its budget.
pub(crate) async fn open_test_store_with(backend: Backend, host: StoreHost) -> Option<TestStore> {
    let Backend::Postgres = backend else {
        let directory = tempfile::tempdir().expect("create isolated SQLite directory");
        let address: String = directory
            .path()
            .join("control.sqlite3")
            .to_str()
            .expect("UTF-8 test path")
            .to_owned();
        let store = open_store_with(&address, host)
            .await
            .expect("open isolated SQLite store");
        return Some(TestStore {
            store,
            directory: Some(directory),
            postgres: None,
            address,
        });
    };
    let url = std::env::var("SQLBUILD_TEST_CONTROL_POSTGRES_URL").expect(
        "PostgreSQL integration requires the disposable database harness; run make test-native",
    );
    let admin = sqlx_postgres::PgPool::connect(&url)
        .await
        .expect("connect to test PostgreSQL");
    let schema = format!("sqb_test_{}", Uuid::now_v7().simple());
    // Writer advisory locks are database-wide, so schemas alone do not isolate contracts.
    // The collation ignores case and punctuation first, as most servers' en_US does, so no read may rely on byte order unasked.
    sqlx_core::query::query(&format!(
        "CREATE DATABASE {schema} TEMPLATE template0 LOCALE_PROVIDER icu ICU_LOCALE 'en-US-u-ka-shifted'"
    ))
        .execute(&admin)
        .await
        .expect("create isolated test database");
    let mut isolated_url = reqwest::Url::parse(&url).expect("test PostgreSQL URL");
    isolated_url.set_path(&schema);
    let url = isolated_url.as_str();
    let setup = sqlx_postgres::PgPool::connect(url)
        .await
        .expect("connect to isolated test database");
    sqlx_core::query::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&setup)
        .await
        .expect("create isolated test schema");
    setup.close().await;
    let separator = ['?', '&'][usize::from(url.contains('?'))];
    let address: String = format!("{url}{separator}options=-csearch_path%3D{schema}");
    let store = open_store_with(&address, host)
        .await
        .expect("open isolated PostgreSQL store");
    Some(TestStore {
        store,
        directory: None,
        postgres: Some((admin, schema)),
        address,
    })
}

pub(crate) async fn close_test_store(test_store: TestStore) {
    close_store(test_store.store).await;
    let Some((admin, schema)) = test_store.postgres else {
        return;
    };
    // A stopped API's change listener can still hold a session; FORCE ends it instead of failing.
    sqlx_core::query::query(&format!("DROP DATABASE {schema} WITH (FORCE)"))
        .execute(&admin)
        .await
        .expect("remove isolated test database");
    admin.close().await;
    drop(test_store.directory);
}

pub(crate) async fn close_store(store: ControlStore) {
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
    else {
        return;
    };
    pool.close().await;
}
