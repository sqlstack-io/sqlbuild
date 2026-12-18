//! A host's control-store schema, its numbered migrations, and what opening a store would do with them.

use crate::migrations::types::{MigrationStep, SchemaStatements};

/// One numbered migration, with its SQL for each store type and an optional data step.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    /// The file name without its number, such as `add_skipped_runs`.
    pub name: &'static str,
    /// Statements for SQLite, separated by `;`.
    pub sqlite: &'static str,
    /// Statements for PostgreSQL, separated by `;`.
    pub postgres: &'static str,
    /// A data change SQL can't make, such as rewriting compressed documents, run after the statements.
    pub step: Option<MigrationStep>,
    /// Whether it drops or adds one of the schema's views, so the upgrade runs `Schema::recreate_views` after its last migration.
    pub rebuilds_views: bool,
}

/// What opening a control store would do to its schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MigrationPlan {
    /// No store yet: create one from the current schema at `version`.
    Create { version: i64 },
    /// The store is at the current `version` already.
    Current { version: i64 },
    /// Apply the numbered migrations `names`, in order, from `from` to `to`.
    Upgrade {
        from: i64,
        to: i64,
        names: Vec<String>,
    },
}

/// A host's schema: its template, the numbered migrations after its baseline, and the statements it owns around them.
#[derive(Clone, Copy, Debug)]
pub struct Schema<'a> {
    /// What `{prefix}` stands for in `schema`, `indexes` and each migration.
    pub prefix: &'static str,
    /// The oldest version this build upgrades; migrations at or below it are squashed away.
    pub baseline_version: i64,
    /// What unversioned SQLite stores record for the baseline.
    pub sqlite_baseline_checksums: &'static [&'static str],
    /// What unversioned PostgreSQL stores record for the baseline.
    pub postgres_baseline_checksums: &'static [&'static str],
    /// The schema template, rendered per database type.
    pub schema: &'a str,
    /// Indexes, applied on every open; like `schema`, a change needs a numbered migration.
    pub indexes: &'a str,
    /// The migrations after the baseline, in order: entry `i` brings a store to version `baseline_version + i + 1`.
    pub migrations: &'a [Migration],
    /// Rendered statements a new store runs before `schema`, such as another crate's tables; part of the checksum.
    pub leading_statements: SchemaStatements,
    /// Creates each of the schema's views the store lacks, after migrations dropped the views they change.
    pub recreate_views: MigrationStep,
    /// Rendered statements every open runs on PostgreSQL before `indexes`.
    pub postgres_open_statements: &'static [&'static str],
    /// The components whose `(version, checksum)` each store records in `{prefix}schema_components`.
    pub components: &'static [&'static str],
}
