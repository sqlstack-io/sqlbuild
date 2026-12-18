//! Rendering a schema's templates for a database type, and reading the schema a store records.

use crate::migrations::models::{Migration, Schema};
use std::collections::BTreeMap;

use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction};

/// `sql` with `schema`'s prefix and `store`'s column types in place of the template's placeholders.
pub(crate) fn render(schema: &Schema<'_>, store: &ControlStore, sql: &str) -> String {
    let postgres = matches!(store, ControlStore::Postgres(_));
    sql.replace("{prefix}", schema.prefix)
        .replace("{uuid}", if postgres { "UUID" } else { "TEXT" })
        .replace("{time}", if postgres { "TIMESTAMPTZ" } else { "TEXT" })
        .replace("{binary}", if postgres { "BYTEA" } else { "BLOB" })
        .replace("{json}", if postgres { "JSONB" } else { "JSON" })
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

/// The statements of `migration` for `store`'s database type, rendered for `schema`.
pub(crate) fn migration_sql(
    store: &ControlStore,
    schema: &Schema<'_>,
    migration: &Migration,
) -> String {
    render(
        schema,
        store,
        match store {
            ControlStore::Sqlite(_) => migration.sqlite,
            ControlStore::Postgres(_) => migration.postgres,
        },
    )
}

/// The non-empty statements of `sql`, trimmed.
pub(crate) fn statements(sql: &str) -> impl Iterator<Item = &str> {
    sql.split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
}

/// Each component's recorded `(checksum, version)` by name; empty for stores from before components.
pub(crate) async fn recorded_components(
    store: &ControlStore,
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, BTreeMap<String, (String, i64)>), ControlError> {
    let exists = match store {
        ControlStore::Sqlite(_) => {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '{prefix}schema_components'"
        }
        ControlStore::Postgres(_) => {
            "SELECT table_name AS name FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = '{prefix}schema_components'"
        }
    };
    let (transaction, tables) = query(transaction, exists, vec![]).await?;
    if tables.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT component, checksum, version FROM {prefix}schema_components",
        vec![],
    )
    .await?;
    let recorded: BTreeMap<String, (String, i64)> = rows
        .iter()
        .filter_map(|row| {
            Some((
                row["component"].as_str()?.to_owned(),
                (
                    row["checksum"].as_str()?.to_owned(),
                    row["version"].as_i64()?,
                ),
            ))
        })
        .collect();
    Ok((transaction, recorded))
}
