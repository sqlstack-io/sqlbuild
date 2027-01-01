//! SQLBuild's control-store schema: its template, baseline and the numbered migrations to it.

use dagnet_store::migrations::constants::{CORE, PUBLICATIONS};
use dagnet_store::migrations::models::{Component, Migration, Schema};

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::store_migrations::_helpers::failed_run_sensors::watch_failed_runs;
use crate::store_migrations::_helpers::old_form_sensors::drop_old_form_sensors;
use crate::store_migrations::_helpers::recall_schema::{recall_schema, recreate_recall_views};
use crate::store_migrations::_helpers::source_links::{
    allow_legacy_writes, legacy_write_statements, restore_legacy_writes,
};
use crate::store_migrations::constants::{
    BASELINE_VERSION, POSTGRES_BASELINE_CHECKSUMS, SQLBUILD_CONCURRENT_INDEXES, SQLBUILD_INDEXES,
    SQLBUILD_SCHEMA, SQLITE_BASELINE_CHECKSUMS,
};

/// The single-version history after the baseline, in order: entry `i` includes `store_migrations/sql/{NNNN}_{name}.{sqlite,postgres}.sql` and brings a store to version `NNNN = BASELINE_VERSION + i + 1`. It ends at `schema_components`; later changes are numbered migrations of a component.
pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        name: "large_project_server",
        sqlite: include_str!("../sql/0002_large_project_server.sqlite.sql"),
        postgres: include_str!("../sql/0002_large_project_server.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "attention_acknowledgement_index",
        sqlite: include_str!("../sql/0003_attention_acknowledgement_index.sqlite.sql"),
        postgres: include_str!("../sql/0003_attention_acknowledgement_index.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "drop_concurrency_source",
        sqlite: include_str!("../sql/0004_drop_concurrency_source.sqlite.sql"),
        postgres: include_str!("../sql/0004_drop_concurrency_source.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "sensor_functions",
        sqlite: include_str!("../sql/0005_sensor_functions.sqlite.sql"),
        postgres: include_str!("../sql/0005_sensor_functions.postgres.sql"),
        step: Some(drop_old_form_sensors),
        rebuilds_views: false,
    },
    Migration {
        name: "node_results",
        sqlite: include_str!("../sql/0006_node_results.sqlite.sql"),
        postgres: include_str!("../sql/0006_node_results.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_output",
        sqlite: include_str!("../sql/0007_run_output.sqlite.sql"),
        postgres: include_str!("../sql/0007_run_output.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "discovered_document",
        sqlite: include_str!("../sql/0008_discovered_document.sqlite.sql"),
        postgres: include_str!("../sql/0008_discovered_document.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "service_accounts",
        sqlite: include_str!("../sql/0009_service_accounts.sqlite.sql"),
        postgres: include_str!("../sql/0009_service_accounts.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_output_read_times",
        sqlite: include_str!("../sql/0010_run_output_read_times.sqlite.sql"),
        postgres: include_str!("../sql/0010_run_output_read_times.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "discovered_assets_document",
        sqlite: include_str!("../sql/0011_discovered_assets_document.sqlite.sql"),
        postgres: include_str!("../sql/0011_discovered_assets_document.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "failed_run_outcome",
        sqlite: include_str!("../sql/0012_failed_run_outcome.sqlite.sql"),
        postgres: include_str!("../sql/0012_failed_run_outcome.postgres.sql"),
        step: Some(watch_failed_runs),
        rebuilds_views: false,
    },
    Migration {
        name: "write_claim_waits",
        sqlite: include_str!("../sql/0013_write_claim_waits.sqlite.sql"),
        postgres: include_str!("../sql/0013_write_claim_waits.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_statement_reads",
        sqlite: include_str!("../sql/0014_run_statement_reads.sqlite.sql"),
        postgres: include_str!("../sql/0014_run_statement_reads.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "blocked_member_status",
        sqlite: include_str!("../sql/0015_blocked_member_status.sqlite.sql"),
        postgres: include_str!("../sql/0015_blocked_member_status.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_node_actions",
        sqlite: include_str!("../sql/0016_run_node_actions.sqlite.sql"),
        postgres: include_str!("../sql/0016_run_node_actions.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "janitor_document",
        sqlite: include_str!("../sql/0017_janitor_document.sqlite.sql"),
        postgres: include_str!("../sql/0017_janitor_document.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "location_work_progress",
        sqlite: include_str!("../sql/0018_location_work_progress.sqlite.sql"),
        postgres: include_str!("../sql/0018_location_work_progress.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_node_changes",
        sqlite: include_str!("../sql/0019_run_node_changes.sqlite.sql"),
        postgres: include_str!("../sql/0019_run_node_changes.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "person_preferences",
        sqlite: include_str!("../sql/0020_person_preferences.sqlite.sql"),
        postgres: include_str!("../sql/0020_person_preferences.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "run_node_warnings",
        sqlite: include_str!("../sql/0021_run_node_warnings.sqlite.sql"),
        postgres: include_str!("../sql/0021_run_node_warnings.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "tick_missed_times",
        sqlite: include_str!("../sql/0022_tick_missed_times.sqlite.sql"),
        postgres: include_str!("../sql/0022_tick_missed_times.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "recall_server_run",
        sqlite: include_str!("../sql/0023_recall_server_run.sqlite.sql"),
        postgres: include_str!("../sql/0023_recall_server_run.postgres.sql"),
        step: None,
        rebuilds_views: true,
    },
    Migration {
        name: "reconcile_hashes",
        sqlite: include_str!("../sql/0024_reconcile_hashes.sqlite.sql"),
        postgres: include_str!("../sql/0024_reconcile_hashes.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "recall_server_requests",
        sqlite: include_str!("../sql/0025_recall_server_requests.sqlite.sql"),
        postgres: include_str!("../sql/0025_recall_server_requests.postgres.sql"),
        step: None,
        rebuilds_views: true,
    },
    Migration {
        name: "plan_polls",
        sqlite: include_str!("../sql/0026_plan_polls.sqlite.sql"),
        postgres: include_str!("../sql/0026_plan_polls.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "recall_run_settings",
        sqlite: include_str!("../sql/0027_recall_run_settings.sqlite.sql"),
        postgres: include_str!("../sql/0027_recall_run_settings.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "recall_history_incomplete",
        sqlite: include_str!("../sql/0028_recall_history_incomplete.sqlite.sql"),
        postgres: include_str!("../sql/0028_recall_history_incomplete.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "variables_document",
        sqlite: include_str!("../sql/0029_variables_document.sqlite.sql"),
        postgres: include_str!("../sql/0029_variables_document.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "sync_completions",
        sqlite: include_str!("../sql/0030_sync_completions.sqlite.sql"),
        postgres: include_str!("../sql/0030_sync_completions.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "declarations_document",
        sqlite: include_str!("../sql/0031_declarations_document.sqlite.sql"),
        postgres: include_str!("../sql/0031_declarations_document.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "shared_sources",
        sqlite: include_str!("../sql/0032_shared_sources.sqlite.sql"),
        postgres: include_str!("../sql/0032_shared_sources.postgres.sql"),
        step: Some(|transaction| Box::pin(allow_legacy_writes(transaction))),
        rebuilds_views: false,
    },
    Migration {
        name: "location_silence",
        sqlite: include_str!("../sql/0033_location_silence.sqlite.sql"),
        postgres: include_str!("../sql/0033_location_silence.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "schema_components",
        sqlite: include_str!("../sql/0034_schema_components.sqlite.sql"),
        postgres: include_str!("../sql/0034_schema_components.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
];

/// SQLite migration 36 recreates the compatibility view, dropping SQLBuild's legacy triggers.
const CORE_MIGRATIONS: [Migration; CORE.migrations.len()] = {
    let mut migrations = [CORE.migrations[0]; CORE.migrations.len()];
    migrations.copy_from_slice(CORE.migrations);
    migrations[1].step = Some(|transaction| Box::pin(restore_legacy_writes(transaction)));
    migrations
};

/// The SQLBuild component's migrations after the history, in order.
pub(crate) const SQLBUILD_MIGRATIONS: &[Migration] = &[
    Migration {
        name: "recall_delivery_decisions",
        sqlite: include_str!("../sql/0035_recall_delivery_decisions.sqlite.sql"),
        postgres: include_str!("../sql/0035_recall_delivery_decisions.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "platform_event_retention",
        sqlite: include_str!("../sql/0036_platform_event_retention.sqlite.sql"),
        postgres: include_str!("../sql/0036_platform_event_retention.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
    Migration {
        name: "location_health_kinds",
        sqlite: include_str!("../sql/0037_location_health_kinds.sqlite.sql"),
        postgres: include_str!("../sql/0037_location_health_kinds.postgres.sql"),
        step: None,
        rebuilds_views: false,
    },
];

/// Publication requests, SQLBuild's tables and Recall all reference the core control plane.
pub(crate) const COMPONENTS: [Component<'static>; 3] = [
    Component {
        migrations: &CORE_MIGRATIONS,
        ..CORE
    },
    PUBLICATIONS,
    Component {
        name: "sqlbuild",
        schema: SQLBUILD_SCHEMA,
        indexes: SQLBUILD_INDEXES,
        concurrent_indexes: SQLBUILD_CONCURRENT_INDEXES,
        migrations: SQLBUILD_MIGRATIONS,
        leading_statements: sqlbuild_leading_statements,
    },
];

/// SQLBuild's schema with the history `migrations` in place of this build's.
pub(crate) const fn sqlbuild_schema<'a>(
    migrations: &'a [Migration],
    components: &'a [Component<'a>],
) -> Schema<'a> {
    Schema {
        prefix: SQLBUILD_STORE_HOST.prefix,
        baseline_version: BASELINE_VERSION,
        sqlite_baseline_checksums: SQLITE_BASELINE_CHECKSUMS,
        postgres_baseline_checksums: POSTGRES_BASELINE_CHECKSUMS,
        migrations,
        components,
        recreate_views: recreate_recall_views,
        postgres_open_statements: &[
            "CREATE INDEX IF NOT EXISTS {prefix}recall_storage ON recall_events(storage_id)",
        ],
    }
}

/// What the SQLBuild component creates before its tables: the rules or triggers that take older servers' source writes, then Recall's tables and views.
fn sqlbuild_leading_statements(postgres: bool) -> Vec<String> {
    let mut statements = legacy_write_statements(postgres);
    statements.extend(recall_schema(postgres));
    statements
}
