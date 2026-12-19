//! One schema template, rendered only at the database type boundary, and the numbered migrations to it.

use dagnet_core::digest::main::sha256_hex::sha256_hex;

use crate::store_migrations::_helpers::failed_run_sensors::watch_failed_runs;
use crate::store_migrations::_helpers::old_form_sensors::drop_old_form_sensors;
use crate::store_migrations::_helpers::recall_schema::recall_schema;
use crate::store_migrations::_helpers::source_links::allow_legacy_writes;
use crate::store_migrations::constants::{
    BASELINE_VERSION, POSTGRES_BASELINE_CHECKSUMS, SQLITE_BASELINE_CHECKSUMS,
};
use crate::store_migrations::models::{StoreMigration, StoreMigrationPlan};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

use crate::changes::constants::SQLBUILD_STORE_HOST;
use crate::store_migrations::constants::{INDEXES, SCHEMA};

/// The migrations after the baseline, in order: entry `i` includes `store_migrations/sql/{NNNN}_{name}.{sqlite,postgres}.sql` and brings a store to version `NNNN = BASELINE_VERSION + i + 1`.
pub(crate) const MIGRATIONS: &[StoreMigration] = &[
    StoreMigration {
        name: "large_project_server",
        sqlite: include_str!("../sql/0002_large_project_server.sqlite.sql"),
        postgres: include_str!("../sql/0002_large_project_server.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "attention_acknowledgement_index",
        sqlite: include_str!("../sql/0003_attention_acknowledgement_index.sqlite.sql"),
        postgres: include_str!("../sql/0003_attention_acknowledgement_index.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "drop_concurrency_source",
        sqlite: include_str!("../sql/0004_drop_concurrency_source.sqlite.sql"),
        postgres: include_str!("../sql/0004_drop_concurrency_source.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "sensor_functions",
        sqlite: include_str!("../sql/0005_sensor_functions.sqlite.sql"),
        postgres: include_str!("../sql/0005_sensor_functions.postgres.sql"),
        step: Some(drop_old_form_sensors),
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "node_results",
        sqlite: include_str!("../sql/0006_node_results.sqlite.sql"),
        postgres: include_str!("../sql/0006_node_results.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_output",
        sqlite: include_str!("../sql/0007_run_output.sqlite.sql"),
        postgres: include_str!("../sql/0007_run_output.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "discovered_document",
        sqlite: include_str!("../sql/0008_discovered_document.sqlite.sql"),
        postgres: include_str!("../sql/0008_discovered_document.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "service_accounts",
        sqlite: include_str!("../sql/0009_service_accounts.sqlite.sql"),
        postgres: include_str!("../sql/0009_service_accounts.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_output_read_times",
        sqlite: include_str!("../sql/0010_run_output_read_times.sqlite.sql"),
        postgres: include_str!("../sql/0010_run_output_read_times.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "discovered_assets_document",
        sqlite: include_str!("../sql/0011_discovered_assets_document.sqlite.sql"),
        postgres: include_str!("../sql/0011_discovered_assets_document.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "failed_run_outcome",
        sqlite: include_str!("../sql/0012_failed_run_outcome.sqlite.sql"),
        postgres: include_str!("../sql/0012_failed_run_outcome.postgres.sql"),
        step: Some(watch_failed_runs),
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "write_claim_waits",
        sqlite: include_str!("../sql/0013_write_claim_waits.sqlite.sql"),
        postgres: include_str!("../sql/0013_write_claim_waits.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_statement_reads",
        sqlite: include_str!("../sql/0014_run_statement_reads.sqlite.sql"),
        postgres: include_str!("../sql/0014_run_statement_reads.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "blocked_member_status",
        sqlite: include_str!("../sql/0015_blocked_member_status.sqlite.sql"),
        postgres: include_str!("../sql/0015_blocked_member_status.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_node_actions",
        sqlite: include_str!("../sql/0016_run_node_actions.sqlite.sql"),
        postgres: include_str!("../sql/0016_run_node_actions.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "janitor_document",
        sqlite: include_str!("../sql/0017_janitor_document.sqlite.sql"),
        postgres: include_str!("../sql/0017_janitor_document.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "location_work_progress",
        sqlite: include_str!("../sql/0018_location_work_progress.sqlite.sql"),
        postgres: include_str!("../sql/0018_location_work_progress.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_node_changes",
        sqlite: include_str!("../sql/0019_run_node_changes.sqlite.sql"),
        postgres: include_str!("../sql/0019_run_node_changes.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "person_preferences",
        sqlite: include_str!("../sql/0020_person_preferences.sqlite.sql"),
        postgres: include_str!("../sql/0020_person_preferences.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "run_node_warnings",
        sqlite: include_str!("../sql/0021_run_node_warnings.sqlite.sql"),
        postgres: include_str!("../sql/0021_run_node_warnings.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "tick_missed_times",
        sqlite: include_str!("../sql/0022_tick_missed_times.sqlite.sql"),
        postgres: include_str!("../sql/0022_tick_missed_times.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "recall_server_run",
        sqlite: include_str!("../sql/0023_recall_server_run.sqlite.sql"),
        postgres: include_str!("../sql/0023_recall_server_run.postgres.sql"),
        step: None,
        rebuilds_recall_views: true,
    },
    StoreMigration {
        name: "reconcile_hashes",
        sqlite: include_str!("../sql/0024_reconcile_hashes.sqlite.sql"),
        postgres: include_str!("../sql/0024_reconcile_hashes.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "recall_server_requests",
        sqlite: include_str!("../sql/0025_recall_server_requests.sqlite.sql"),
        postgres: include_str!("../sql/0025_recall_server_requests.postgres.sql"),
        step: None,
        rebuilds_recall_views: true,
    },
    StoreMigration {
        name: "plan_polls",
        sqlite: include_str!("../sql/0026_plan_polls.sqlite.sql"),
        postgres: include_str!("../sql/0026_plan_polls.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "recall_run_settings",
        sqlite: include_str!("../sql/0027_recall_run_settings.sqlite.sql"),
        postgres: include_str!("../sql/0027_recall_run_settings.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "recall_history_incomplete",
        sqlite: include_str!("../sql/0028_recall_history_incomplete.sqlite.sql"),
        postgres: include_str!("../sql/0028_recall_history_incomplete.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "variables_document",
        sqlite: include_str!("../sql/0029_variables_document.sqlite.sql"),
        postgres: include_str!("../sql/0029_variables_document.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "sync_completions",
        sqlite: include_str!("../sql/0030_sync_completions.sqlite.sql"),
        postgres: include_str!("../sql/0030_sync_completions.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "declarations_document",
        sqlite: include_str!("../sql/0031_declarations_document.sqlite.sql"),
        postgres: include_str!("../sql/0031_declarations_document.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "shared_sources",
        sqlite: include_str!("../sql/0032_shared_sources.sqlite.sql"),
        postgres: include_str!("../sql/0032_shared_sources.postgres.sql"),
        step: Some(|transaction| Box::pin(allow_legacy_writes(transaction))),
        rebuilds_recall_views: false,
    },
    StoreMigration {
        name: "location_silence",
        sqlite: include_str!("../sql/0033_location_silence.sqlite.sql"),
        postgres: include_str!("../sql/0033_location_silence.postgres.sql"),
        step: None,
        rebuilds_recall_views: false,
    },
];

/// The schema version a store created by this build has.
pub(crate) fn current_version(migrations: &[StoreMigration]) -> i64 {
    BASELINE_VERSION + i64::try_from(migrations.len()).unwrap_or(i64::MAX - BASELINE_VERSION)
}

pub(crate) fn statements(sql: &str) -> impl Iterator<Item = &str> {
    sql.split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
}

/// The checksum of the schema this build creates, recorded with its version.
pub(crate) fn schema_digest(store: &ControlStore) -> String {
    schema_text_digest(&recall_schema(store).join(";\n"), SCHEMA, INDEXES)
}

/// The checksum of a schema's Recall DDL, `schema.sql` and `indexes.sql`, whatever line endings Git used.
pub(crate) fn schema_text_digest(recall: &str, schema: &str, indexes: &str) -> String {
    sha256_hex(
        format!("{recall}\n{schema}\n{indexes}")
            .replace("\r\n", "\n")
            .replace("{prefix}", SQLBUILD_STORE_HOST.prefix)
            .as_bytes(),
    )
}

/// The statements of `migration` for `store`'s database type.
pub(crate) fn migration_sql(store: &ControlStore, migration: &StoreMigration) -> String {
    render(
        store,
        match store {
            ControlStore::Sqlite(_) => migration.sqlite,
            ControlStore::Postgres(_) => migration.postgres,
        },
    )
}

/// The store's recorded `(checksum, version)`; the version is `None` for stores from before versioning.
pub(crate) async fn recorded_schema(
    store: &ControlStore,
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Option<(String, Option<i64>)>), ControlError> {
    let columns = match store {
        ControlStore::Sqlite(_) => "SELECT name FROM pragma_table_info('{prefix}schema_version')",
        ControlStore::Postgres(_) => {
            "SELECT column_name AS name FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = '{prefix}schema_version'"
        }
    };
    let (transaction, columns) = query(transaction, columns, vec![]).await?;
    let has = |name: &str| columns.iter().any(|row| row["name"].as_str() == Some(name));
    if !has("checksum") {
        return Ok((transaction, None));
    }
    let select = if has("version") {
        "SELECT checksum, version FROM {prefix}schema_version"
    } else {
        "SELECT checksum, NULL AS version FROM {prefix}schema_version"
    };
    let (transaction, rows) = query(transaction, select, vec![]).await?;
    let recorded = rows.first().map(|row| {
        (
            row["checksum"].as_str().unwrap_or_default().to_owned(),
            row["version"].as_i64(),
        )
    });
    Ok((transaction, recorded))
}

/// What opening a store with `recorded` schema does, or why this build refuses it.
pub(crate) fn migration_plan(
    store: &ControlStore,
    recorded: Option<(&str, Option<i64>)>,
    migrations: &[StoreMigration],
) -> Result<StoreMigrationPlan, ControlError> {
    let current = current_version(migrations);
    let Some((checksum, version)) = recorded else {
        return Ok(StoreMigrationPlan::Create { version: current });
    };
    let baseline_checksums = match store {
        ControlStore::Sqlite(_) => SQLITE_BASELINE_CHECKSUMS,
        ControlStore::Postgres(_) => POSTGRES_BASELINE_CHECKSUMS,
    };
    let version = match version {
        Some(version) => version,
        None if baseline_checksums.contains(&checksum) => BASELINE_VERSION,
        None => return Err(refusal(store, Refusal::OlderThanBaseline)),
    };
    if version > current {
        return Err(refusal(store, Refusal::Newer { version, current }));
    }
    if version < BASELINE_VERSION {
        return Err(refusal(store, Refusal::OlderThanBaseline));
    }
    if version == current && !matches!(recorded, Some((_, None))) {
        return if checksum == schema_digest(store) {
            Ok(StoreMigrationPlan::Current { version })
        } else {
            Err(refusal(store, Refusal::Mismatch { version }))
        };
    }
    let pending = &migrations[usize::try_from(version - BASELINE_VERSION).unwrap_or(0)..];
    Ok(StoreMigrationPlan::Upgrade {
        from: version,
        to: current,
        names: pending
            .iter()
            .zip(version + 1..)
            .map(|(migration, number)| format!("{number:04}_{}", migration.name))
            .collect(),
    })
}

enum Refusal {
    Newer { version: i64, current: i64 },
    OlderThanBaseline,
    Mismatch { version: i64 },
}

/// Why this build refuses a store, and how to start a new one.
fn refusal(store: &ControlStore, refusal: Refusal) -> ControlError {
    let (scope, command) = recreate_command(store);
    let recreate = format!(
        "To start a new, empty store, which discards its run history{scope}, stop every \
         server using it and run: {command}"
    );
    ControlError::Schema(match refusal {
        Refusal::Newer { version, current } => format!(
            "this control store's schema is version {version}, newer than this build's \
             version {current}; upgrade this server to the release that last opened it or a later one"
        ),
        Refusal::OlderThanBaseline => format!(
            "this control store's schema is older than version {BASELINE_VERSION}, the oldest \
             this build upgrades; open it once with an earlier release that still has the \
             migrations it needs, then with this one. {recreate}"
        ),
        Refusal::Mismatch { version } => format!(
            "this control store's schema doesn't match this build's, although both are version \
             {version}; the build's schema changed without a migration. {recreate}"
        ),
    })
}

/// The scope of what recreating `store` discards, and the command that does it.
fn recreate_command(store: &ControlStore) -> (&'static str, String) {
    let quote = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    match store {
        ControlStore::Sqlite(path) => {
            let path = path.to_string_lossy();
            let command = format!(
                "rm -f {} {} {}",
                quote(&path),
                quote(&format!("{path}-wal")),
                quote(&format!("{path}-shm"))
            );
            ("", command)
        }
        ControlStore::Postgres(pool) => {
            let options = pool.connect_options();
            let host = options.get_socket().map_or_else(
                || options.get_host().to_owned(),
                |socket| socket.to_string_lossy().into_owned(),
            );
            let target = format!(
                "-h {} -p {} -U {} {}",
                quote(&host),
                options.get_port(),
                quote(options.get_username()),
                quote(options.get_database().unwrap_or(options.get_username()))
            );
            (
                " and everything else in that database",
                format!("dropdb {target} && createdb {target}"),
            )
        }
    }
}

pub(crate) fn render(store: &ControlStore, sql: &str) -> String {
    let postgres = matches!(store, ControlStore::Postgres(_));
    sql.replace("{prefix}", SQLBUILD_STORE_HOST.prefix)
        .replace("{uuid}", if postgres { "UUID" } else { "TEXT" })
        .replace("{time}", if postgres { "TIMESTAMPTZ" } else { "TEXT" })
        .replace("{binary}", if postgres { "BYTEA" } else { "BLOB" })
        .replace("{json}", if postgres { "JSONB" } else { "JSON" })
}
