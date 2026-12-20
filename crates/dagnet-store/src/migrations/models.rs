//! A host's control-store schema: its components, the history before them, and what opening a store would do.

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

/// What opening a control store would do to one versioned part of its schema.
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

/// What opening a control store would do: to the history every component starts from, then to each component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorePlan {
    pub history: MigrationPlan,
    /// Each component's plan, by name, in creation order.
    pub components: Vec<(&'static str, MigrationPlan)>,
}

/// One part of a host's schema, created after the parts before it and versioned on its own in `{prefix}schema_components`.
#[derive(Clone, Copy, Debug)]
pub struct Component<'a> {
    /// Its row in `{prefix}schema_components`, such as `core`.
    pub name: &'static str,
    /// Its template, rendered per database type.
    pub schema: &'a str,
    /// Its indexes, applied on every open; like `schema`, a change needs a numbered migration.
    pub indexes: &'a str,
    /// Its migrations after the baseline, in order: entry `i` brings it to the history's last version plus `i + 1`.
    pub migrations: &'a [Migration],
    /// Rendered statements it creates before `schema`, such as another crate's tables; part of its checksum.
    pub leading_statements: SchemaStatements,
}

/// A host's schema: the single-version history older stores carry, then its components.
#[derive(Clone, Copy, Debug)]
pub struct Schema<'a> {
    /// What `{prefix}` stands for in every template and migration.
    pub prefix: &'static str,
    /// The oldest history version this build upgrades; migrations at or below it are squashed away.
    pub baseline_version: i64,
    /// What unversioned SQLite stores record for the history's baseline.
    pub sqlite_baseline_checksums: &'static [&'static str],
    /// What unversioned PostgreSQL stores record for the history's baseline.
    pub postgres_baseline_checksums: &'static [&'static str],
    /// The history's migrations after its baseline, in order; its last version is where every component's baseline starts.
    pub migrations: &'a [Migration],
    /// The components, in creation order: a component may reference only the tables of those before it.
    pub components: &'a [Component<'a>],
    /// Creates each of the schema's views the store lacks, after migrations dropped the views they change.
    pub recreate_views: MigrationStep,
    /// Rendered statements every open runs on PostgreSQL before the indexes.
    pub postgres_open_statements: &'static [&'static str],
}
