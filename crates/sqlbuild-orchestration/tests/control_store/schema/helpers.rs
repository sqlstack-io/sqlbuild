//! Row readers and a killable writer process shared by the control-store schema contracts.

use crate::authorization::constants::SERVICE_KEY_PREFIX;
use crate::authorization::models::Action;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::main::open_store::open_store;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::schema::test_types::StoreDialect;
use crate::control_store::tests::store_helpers::{close_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::store_migrations::_helpers::migration::COMPONENTS;
use crate::store_migrations::_helpers::migration::MIGRATIONS;
use crate::store_migrations::_helpers::migration::sqlbuild_schema;
use crate::store_migrations::constants::{
    BASELINE_VERSION, POSTGRES_BASELINE_CHECKSUMS, SQLITE_BASELINE_CHECKSUMS,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::service_accounts::create_service_account::create_service_account;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::{NewServiceAccount, ServiceAccountAuthority};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::migrations::models::{Component, Migration};
use dagnet_store::migrations::testing::migration_sql;
use dagnet_store::migrations::testing::statements;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::types::Row;

const CHILD_STORE_VARIABLE: &str = "SQLBUILD_TEST_CRASH_STORE";
const ACKNOWLEDGED: &str = "committed ";

pub(crate) fn text(row: &Row, key: &str) -> String {
    row[key].as_str().expect("text column").to_owned()
}

/// In a `kill_writer_after` process, commit one location at a time and acknowledge each, forever.
pub(crate) fn write_until_killed_when_spawned() {
    let Ok(path) = std::env::var(CHILD_STORE_VARIABLE) else {
        return;
    };
    run(async {
        let store = open_store(&path).await.expect("open store");
        migrate_store(&store).await.expect("migrate store");
        for index in 0..u64::MAX {
            create_location(&store, &format!("orders-{index}"), "test-admin")
                .await
                .expect("create location");
            println!("{ACKNOWLEDGED}{index}");
        }
    });
}

/// Kill a writer running `test` after `commits` acknowledgements; return them and the WAL bytes.
pub(crate) fn kill_writer_after(test: &str, path: &Path, commits: usize) -> (usize, u64) {
    let name = format!(
        "{}::{test}",
        module_path!()
            .split_once("::")
            .expect("crate path")
            .1
            .rsplit_once("::")
            .expect("schema module")
            .0
    );
    let mut child = Command::new(std::env::current_exe().expect("test binary"))
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD_STORE_VARIABLE, path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start writer process");
    let acknowledged = BufReader::new(child.stdout.take().expect("writer output"))
        .lines()
        .map(|line| line.expect("writer line"))
        .filter(|line| line.starts_with(ACKNOWLEDGED))
        .take(commits)
        .count();
    child.kill().expect("kill writer");
    child.wait().expect("reap writer");
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let wal_bytes = std::fs::metadata(wal).map_or(0, |metadata| metadata.len());
    (acknowledged, wal_bytes)
}

/// The number of locations a reopened store holds.
pub(crate) fn surviving_locations(path: &Path) -> usize {
    run(async {
        let store = open_store(path.to_str().expect("UTF-8 path"))
            .await
            .expect("reopen store");
        let transaction = begin(&store, TransactionMode::Read)
            .await
            .expect("begin read");
        let (transaction, rows) = query(
            transaction,
            "SELECT COUNT(*) AS locations FROM sqb_locations",
            vec![],
        )
        .await
        .expect("count locations");
        commit(transaction).await.expect("finish read");
        usize::try_from(rows[0]["locations"].as_i64().expect("count")).expect("count")
    })
}

/// Commit `commits` rows of `bytes` each, one transaction at a time with none overlapping; return the WAL bytes.
pub(crate) fn wal_bytes_after_sequential_writes(path: &Path, commits: usize, bytes: usize) -> u64 {
    run(async {
        let store = open_store(path.to_str().expect("UTF-8 path"))
            .await
            .expect("open store");
        let transaction = begin(&store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(transaction, "CREATE TABLE wal_probe (payload TEXT)", vec![])
            .await
            .expect("create probe table");
        commit(transaction).await.expect("commit table");
        for index in 0..commits {
            let transaction = begin(&store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "INSERT INTO wal_probe (payload) VALUES ($1)",
                vec![Parameter::Text(format!("{index:0>bytes$}"))],
            )
            .await
            .expect("write probe row");
            commit(transaction).await.expect("commit probe row");
        }
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        std::fs::metadata(wal).map_or(0, |metadata| metadata.len())
    })
}

const BASELINE_SQLITE: &str = include_str!("baseline/sqlite.sql");
const BASELINE_POSTGRES: &str = include_str!("baseline/postgres.sql");
pub(crate) const BASELINE_ROWS: &str = include_str!("baseline/rows.sql");
const SHAPE_SQLITE: &str = "SELECT type || ' ' || name || ': ' || COALESCE(sql, '') AS item \
    FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' AND tbl_name <> 'sqb_schema_version'";
const SHAPE_POSTGRES: &str = "SELECT 'column ' || table_name || '.' || column_name || ' ' || data_type \
    || ' ' || is_nullable || ' ' || COALESCE(column_default, '') AS item \
    FROM information_schema.columns WHERE table_schema = current_schema() \
    AND table_name <> 'sqb_schema_version' \
    UNION ALL SELECT 'constraint ' || conrelid::regclass::text || ' ' || conname || ' ' \
    || pg_get_constraintdef(oid) FROM pg_constraint \
    WHERE connamespace = current_schema()::regnamespace \
    AND conrelid::regclass::text <> 'sqb_schema_version' \
    UNION ALL SELECT 'index ' || indexname || ' ' || replace(indexdef, current_schema() || '.', '') \
    FROM pg_indexes \
    WHERE schemaname = current_schema() AND tablename <> 'sqb_schema_version' \
    UNION ALL SELECT 'view ' || viewname || ' ' || definition FROM pg_views \
    WHERE schemaname = current_schema() \
    UNION ALL SELECT 'rule ' || tablename || '.' || rulename || ' ' \
    || replace(definition, current_schema() || '.', '') FROM pg_rules \
    WHERE schemaname = current_schema()";
/// The SQLite facts the migration contracts use.
pub(crate) const SQLITE_STORE: StoreDialect = StoreDialect {
    backend: Backend::Sqlite,
    baseline_schema: BASELINE_SQLITE,
    baseline_checksum: SQLITE_BASELINE_CHECKSUMS[0],
    time_type: "TEXT",
    shape_sql: SHAPE_SQLITE,
    recreate_command: "rm -f '",
};
/// The PostgreSQL facts the migration contracts use.
pub(crate) const POSTGRES_STORE: StoreDialect = StoreDialect {
    backend: Backend::Postgres,
    baseline_schema: BASELINE_POSTGRES,
    baseline_checksum: POSTGRES_BASELINE_CHECKSUMS[0],
    time_type: "TIMESTAMPTZ",
    shape_sql: SHAPE_POSTGRES,
    recreate_command: "dropdb -h '",
};
/// The tables `rows.sql` fills: installation, locations, people, roles, tokens, triggers, run nodes and runs.
pub(crate) const POPULATED_TABLES: [&str; 10] = [
    "sqb_installation",
    "sqb_locations",
    "sqb_snapshots",
    "sqb_principals",
    "sqb_role_assignments",
    "sqb_access_tokens",
    "sqb_triggers",
    "sqb_trigger_state",
    "sqb_run_nodes",
    "sqb_runs",
];

/// Run `statements` (separated by blank lines) in bounded fixture writes.
async fn execute_all(store: &ControlStore, statements: &[&str]) {
    for batch in statements.chunks(40) {
        let mut transaction = begin(store, TransactionMode::Write)
            .await
            .expect("begin write");
        for statement in batch {
            (transaction, _) = query(transaction, statement, vec![])
                .await
                .unwrap_or_else(|error| panic!("{statement}: {error}"));
        }
        commit(transaction).await.expect("commit");
    }
}

fn blank_line_statements(sql: &str) -> Vec<&str> {
    sql.split(";\n\n")
        .map(|statement| statement.trim().trim_end_matches(';'))
        .filter(|statement| !statement.is_empty())
        .collect()
}

/// SQLBuild's components as a release whose history ended early shipped them: their migrations follow the full history, so such a release had none.
pub(crate) const RELEASED_COMPONENTS: [Component<'static>; 2] = [
    Component {
        migrations: &[],
        ..COMPONENTS[0]
    },
    Component {
        migrations: &[],
        ..COMPONENTS[1]
    },
];

/// A store as a release before schema versions left it: `dialect`'s baseline schema and checksum, and `rows.sql`.
pub(crate) async fn create_unversioned_baseline(
    store: &ControlStore,
    dialect: &StoreDialect,
    checksum: &str,
) {
    let version_table = format!(
        "CREATE TABLE sqb_schema_version (singleton BIGINT PRIMARY KEY CHECK (singleton = 1), \
         checksum TEXT NOT NULL, applied_at {} NOT NULL)",
        dialect.time_type
    );
    let stamp = format!(
        "INSERT INTO sqb_schema_version (singleton, checksum, applied_at) \
         VALUES (1, '{checksum}', '2026-11-01T08:00:00Z')"
    );
    let installation = "INSERT INTO sqb_installation (singleton, installation_id, created_at) \
         VALUES (1, '018f0000-0000-7000-8000-000000000000', '2026-11-01T08:00:00Z')";
    let (schema, rows) = (
        dialect.baseline_schema.replace("\r\n", "\n"),
        BASELINE_ROWS.replace("\r\n", "\n"),
    );
    let mut statements: Vec<&str> = vec![version_table.as_str()];
    statements.extend(blank_line_statements(&schema));
    statements.extend([installation, stamp.as_str()]);
    statements.extend(blank_line_statements(&rows));
    execute_all(store, &statements).await;
}

/// Run `sql`'s `;`-separated statements in one write transaction.
pub(crate) async fn execute(store: &ControlStore, sql: &str) {
    let statements: Vec<&str> = sql
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect();
    execute_all(store, &statements).await;
}

/// The store's tables, columns, constraints, indexes and views, normalised so equal schemas compare equal.
pub(crate) async fn schema_shape(store: &ControlStore, dialect: &StoreDialect) -> Vec<String> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("begin read");
    let (transaction, rows) = query(transaction, dialect.shape_sql, vec![])
        .await
        .expect("read schema");
    commit(transaction).await.expect("finish read");
    let mut shape: Vec<String> = rows
        .iter()
        .map(|row| {
            let item: String = text(row, "item").replace('"', "");
            let words: Vec<&str> = item.split_whitespace().collect();
            words
                .join(" ")
                .replace("( ", "(")
                .replace(" )", ")")
                .replace(" ,", ",")
        })
        .collect();
    shape.sort();
    shape
}

/// Every row of `tables`, in primary-key order, on new connections: PostgreSQL refuses a `SELECT *` prepared before a column was added.
pub(crate) async fn table_rows(store: &ControlStore, tables: &[&str]) -> Vec<Vec<Row>> {
    let reader: ControlStore = second_store(store).await;
    let mut transaction = begin(&reader, TransactionMode::Read)
        .await
        .expect("begin read");
    let mut all: Vec<Vec<Row>> = Vec::new();
    for table in tables {
        let rows: Vec<Row>;
        (transaction, rows) = query(
            transaction,
            &format!("SELECT * FROM {table} ORDER BY 1"),
            vec![],
        )
        .await
        .expect("read table");
        all.push(rows);
    }
    commit(transaction).await.expect("finish read");
    close_store(reader).await;
    all
}

/// `rows` with only the columns each table's first `before` row has, so columns a migration added don't count as changes.
pub(crate) fn without_added_columns(rows: Vec<Vec<Row>>, before: &[Vec<Row>]) -> Vec<Vec<Row>> {
    rows.into_iter()
        .zip(before)
        .map(|(table, old)| {
            let Some(columns) = old.first() else {
                return table;
            };
            table
                .into_iter()
                .map(|mut row| {
                    row.retain(|column, _| columns.contains_key(column));
                    row
                })
                .collect()
        })
        .collect()
}

/// `rows` without the columns later migrations move elsewhere: core 0035 moves `rewrite_history` into each run's request.
pub(crate) fn without_moved_columns(mut rows: Vec<Vec<Row>>) -> Vec<Vec<Row>> {
    for row in rows.iter_mut().flatten() {
        row.remove("rewrite_history");
    }
    rows
}

/// The text `item` column of every row `sql` returns, in its order.
pub(crate) async fn query_items(store: &ControlStore, sql: &str) -> Vec<String> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("begin read");
    let (transaction, rows) = query(transaction, sql, vec![])
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
    commit(transaction).await.expect("finish read");
    rows.iter().map(|row| text(row, "item")).collect()
}

/// The key of a service account the store's owner adds, which needs the service account tables.
pub(crate) async fn service_account_key(store: &ControlStore) -> String {
    let context = AuditContext {
        actor: "local-control-store-owner".into(),
        granting_role: "control-store-owner".into(),
        request_id: uuid::Uuid::now_v7(),
        ip_address: None,
    };
    let request = NewServiceAccount {
        name: "orders-deploy".into(),
        description: None,
        role: BuiltinRole::Developer,
    };
    create_service_account::<Action>(
        store,
        (&context, ServiceAccountAuthority::Owner),
        (&request, None),
        SERVICE_KEY_PREFIX,
    )
    .await
    .expect("a service account")
    .key
    .0
}

/// The store's recorded schema version.
pub(crate) async fn recorded_version(store: &ControlStore) -> Option<i64> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("begin read");
    let (transaction, rows) = query(transaction, "SELECT * FROM sqb_schema_version", vec![])
        .await
        .expect("read version");
    commit(transaction).await.expect("finish read");
    rows.first()
        .and_then(|row| row.get("version"))
        .and_then(serde_json::Value::as_i64)
}

/// SQLite statements rebuilding `sqb_runs` with `skipped` added to its status check, and its indexes; empty on PostgreSQL.
pub(crate) async fn rebuilt_runs_table(store: &ControlStore) -> &'static str {
    let ControlStore::Sqlite(_) = store else {
        return "";
    };
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("begin read");
    let (transaction, rows) = query(
        transaction,
        "SELECT type, sql FROM sqlite_master WHERE tbl_name = 'sqb_runs' AND sql IS NOT NULL \
         ORDER BY type DESC",
        vec![],
    )
    .await
    .expect("read sqb_runs definition");
    commit(transaction).await.expect("finish read");
    let mut definitions = rows.iter().map(|row| text(row, "sql"));
    let table = definitions
        .next()
        .expect("sqb_runs table")
        .replacen("CREATE TABLE sqb_runs", "CREATE TABLE sqb_runs_rebuilt", 1)
        .replace("'cancelled'))", "'cancelled', 'skipped'))");
    let indexes: Vec<String> = definitions.collect();
    let sql = format!(
        "{table};\nINSERT INTO sqb_runs_rebuilt SELECT * FROM sqb_runs;\nDROP TABLE sqb_runs;\n\
         ALTER TABLE sqb_runs_rebuilt RENAME TO sqb_runs;\n{}",
        indexes.join(";\n")
    );
    Box::leak(sql.into_boxed_str())
}

/// The numbered names a migration plan lists for `migrations` after version `from`.
pub(crate) fn migration_names(migrations: &[Migration], from: i64) -> Vec<String> {
    migrations
        .iter()
        .skip(usize::try_from(from - 1).expect("version at or after the baseline"))
        .zip(from + 1..)
        .map(|(migration, number)| format!("{number:04}_{}", migration.name))
        .collect()
}

/// Open each of `rounds` new SQLite store files from `openers` connections at once, as a server and `sqb admin` started together do; the errors of the opens that failed.
pub(crate) fn concurrent_first_opens((openers, rounds): (usize, usize)) -> Vec<String> {
    run(async {
        let mut failed = Vec::new();
        for _ in 0..rounds {
            let directory = tempfile::tempdir().expect("store directory");
            let path = directory.path().join("control.sqlite3");
            let address = path.to_str().expect("UTF-8 path");
            let opened =
                futures_util::future::join_all((0..openers).map(|_| open_store(address))).await;
            failed.extend(
                opened
                    .into_iter()
                    .filter_map(Result::err)
                    .map(|error| error.to_string()),
            );
        }
        failed
    })
}

/// Each migration number in `directory` whose SQLite and PostgreSQL files don't name exactly the migration `migrations` holds at that version, and each migration with no files, as `NNNN: <files> / <migration>`.
pub(crate) fn migration_file_mismatches(directory: &Path, migrations: &[Migration]) -> Vec<String> {
    let mut files: std::collections::BTreeMap<i64, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(directory).expect("migration directory") {
        let name = entry.expect("migration file").file_name();
        let name = name.to_string_lossy();
        let (number, rest) = name.split_once('_').expect("numbered migration file");
        let migration = rest
            .strip_suffix(".sqlite.sql")
            .or_else(|| rest.strip_suffix(".postgres.sql"))
            .expect("SQLite or PostgreSQL migration file");
        files
            .entry(number.parse().expect("migration number"))
            .or_default()
            .insert(format!("{migration}.{}", &rest[migration.len() + 1..]));
    }
    let versions = (0..migrations.len()).map(|index| BASELINE_VERSION + 1 + index as i64);
    files
        .keys()
        .copied()
        .chain(versions)
        .collect::<std::collections::BTreeSet<i64>>()
        .into_iter()
        .filter_map(|number| {
            let migration = usize::try_from(number - BASELINE_VERSION - 1)
                .ok()
                .and_then(|index| migrations.get(index))
                .map(|migration| migration.name);
            let found = files.remove(&number).unwrap_or_default();
            let expected: std::collections::BTreeSet<String> = migration
                .into_iter()
                .flat_map(|name| [format!("{name}.postgres.sql"), format!("{name}.sqlite.sql")])
                .collect();
            (found != expected).then(|| {
                let found: Vec<String> = found.into_iter().collect();
                format!(
                    "{number:04}: {} / {}",
                    found.join(" "),
                    migration.unwrap_or("none")
                )
            })
        })
        .collect()
}

/// A baseline store taken through its first `applied` migrations and stamped with that version, without Recall view rebuilds.
pub(crate) async fn older_release(store: &ControlStore, applied: usize) {
    let mut transaction = begin(store, TransactionMode::Migrate).await.expect("begin");
    let migrations = &MIGRATIONS[..applied];
    let sql: Vec<String> = migrations
        .iter()
        .map(|migration| migration_sql(store, &sqlbuild_schema(MIGRATIONS, &COMPONENTS), migration))
        .collect();
    let steps: Vec<_> = migrations
        .iter()
        .filter_map(|migration| migration.step)
        .collect();
    for statement in sql.iter().flat_map(|sql| statements(sql)) {
        (transaction, _) = query(transaction, statement, vec![])
            .await
            .expect("migrate");
    }
    for step in steps {
        transaction = step(transaction).await.expect("data step");
    }
    let version = BASELINE_VERSION + i64::try_from(applied).expect("small");
    (transaction, _) = query(
        transaction,
        "ALTER TABLE sqb_schema_version ADD COLUMN version BIGINT",
        vec![],
    )
    .await
    .expect("versioned");
    (transaction, _) = query(
        transaction,
        "UPDATE sqb_schema_version SET version = $1, checksum = $2",
        vec![
            Parameter::Integer(version),
            Parameter::Text("an older release's schema".to_owned()),
        ],
    )
    .await
    .expect("stamp");
    commit(transaction).await.expect("commit");
}

/// Each component row as `(component version checksum, applied_at)`, in component order.
pub(crate) async fn component_rows(store: &ControlStore) -> Vec<(String, String)> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("begin read");
    let (transaction, rows) = query(
        transaction,
        "SELECT component, version, checksum, CAST(applied_at AS TEXT) AS applied_at \
         FROM sqb_schema_components ORDER BY component",
        vec![],
    )
    .await
    .expect("read components");
    commit(transaction).await.expect("finish read");
    rows.iter()
        .map(|row| {
            (
                format!(
                    "{} {} {}",
                    text(row, "component"),
                    row["version"].as_i64().unwrap_or(-1),
                    text(row, "checksum")
                ),
                text(row, "applied_at"),
            )
        })
        .collect()
}
