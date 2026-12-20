//! Test support for a host's own schema tests: the versions, checksums and plan a schema gives, and a migration's statements.

use crate::migrations::models::{Component, Migration, MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// The history version a store reaches before its components.
pub fn current_version(schema: &Schema<'_>) -> i64 {
    crate::migrations::_helpers::plan::current_version(schema)
}

/// The checksum a store records for `component`, for PostgreSQL when `postgres`.
pub fn component_digest(component: &Component<'_>, postgres: bool) -> String {
    crate::migrations::_helpers::plan::component_digest(component, postgres)
}

/// The version `component` of `schema` has once its migrations have run.
pub fn component_version(schema: &Schema<'_>, component: &Component<'_>) -> i64 {
    crate::migrations::_helpers::plan::component_version(schema, component)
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
