//! Test support for a host's own schema tests: the version, checksum and plan a schema gives, and a migration's statements.

use crate::migrations::models::{Migration, MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// The version a store created from `schema` has.
pub fn current_version(schema: &Schema<'_>) -> i64 {
    crate::migrations::_helpers::plan::current_version(schema)
}

/// The checksum a store created from `schema` records, for PostgreSQL when `postgres`.
pub fn schema_digest(schema: &Schema<'_>, postgres: bool) -> String {
    crate::migrations::_helpers::plan::schema_digest(schema, postgres)
}

/// What opening `store`, whose recorded `(checksum, version)` is `recorded`, does with `schema`.
pub fn migration_plan(
    store: &ControlStore,
    recorded: Option<(&str, Option<i64>)>,
    schema: &Schema<'_>,
) -> Result<MigrationPlan, ControlError> {
    crate::migrations::_helpers::plan::migration_plan(store, recorded, schema)
}

/// The statements of `migration` for `store`'s database type, rendered for `schema`.
pub fn migration_sql(store: &ControlStore, schema: &Schema<'_>, migration: &Migration) -> String {
    crate::migrations::_helpers::schema_text::migration_sql(store, schema, migration)
}

/// The non-empty statements of `sql`, trimmed.
pub fn statements(sql: &str) -> Vec<&str> {
    crate::migrations::_helpers::schema_text::statements(sql).collect()
}
