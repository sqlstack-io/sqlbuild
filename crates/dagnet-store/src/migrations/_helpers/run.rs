//! Creating a control store or applying its pending migrations, under the same lock as every other write.

use uuid::Uuid;

use crate::migrations::_helpers::plan::{migration_plan, schema_digest};
use crate::migrations::_helpers::schema_text::{
    migration_sql, recorded_schema, render, statements,
};
use crate::migrations::models::{MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// Create `schema` or apply its pending migrations in one transaction, then add any missing additive indexes.
pub(crate) async fn migrate_with(
    store: &ControlStore,
    schema: &Schema<'_>,
) -> Result<(), ControlError> {
    let postgres = matches!(store, ControlStore::Postgres(_));
    let transaction = begin(store, TransactionMode::Migrate).await?;
    let (mut transaction, recorded) = recorded_schema(store, transaction).await?;
    let plan = migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        schema,
    )?;
    let digest = schema_digest(schema, postgres);
    let now = transaction.now;
    let version = match plan {
        MigrationPlan::Current { version } | MigrationPlan::Create { version } => version,
        MigrationPlan::Upgrade { to, .. } => to,
    };
    match plan {
        MigrationPlan::Current { .. } => {}
        MigrationPlan::Create { version } => {
            (transaction, _) = query(transaction, &render(schema, store,
                "CREATE TABLE {prefix}schema_version (singleton BIGINT PRIMARY KEY CHECK (singleton = 1), \
                 checksum TEXT NOT NULL, applied_at {time} NOT NULL, version BIGINT)"), vec![]).await?;
            for statement in (schema.leading_statements)(postgres) {
                (transaction, _) = query(transaction, &statement, vec![]).await?;
            }
            for statement in statements(schema.schema) {
                (transaction, _) =
                    query(transaction, &render(schema, store, statement), vec![]).await?;
            }
            (transaction, _) = query(transaction,
                "INSERT INTO {prefix}installation (singleton, installation_id, created_at) VALUES (1, $1, $2)",
                vec![Parameter::Id(Uuid::now_v7()), Parameter::Time(now)]).await?;
            (transaction, _) = query(
                transaction,
                "INSERT INTO {prefix}schema_version (singleton, checksum, applied_at, version) \
                 VALUES (1, $1, $2, $3)",
                vec![
                    Parameter::Text(digest.clone()),
                    Parameter::Time(now),
                    Parameter::Integer(version),
                ],
            )
            .await?;
        }
        MigrationPlan::Upgrade { from, to, .. } => {
            if recorded
                .as_ref()
                .is_some_and(|(_, version)| version.is_none())
            {
                (transaction, _) = query(
                    transaction,
                    "ALTER TABLE {prefix}schema_version ADD COLUMN version BIGINT",
                    vec![],
                )
                .await?;
            }
            let pending =
                &schema.migrations[usize::try_from(from - schema.baseline_version).unwrap_or(0)..];
            for migration in pending {
                let sql = migration_sql(store, schema, migration);
                for statement in statements(&sql) {
                    (transaction, _) = query(transaction, statement, vec![]).await?;
                }
                if let Some(step) = migration.step {
                    transaction = step(transaction).await?;
                }
            }
            if pending.iter().any(|migration| migration.rebuilds_views) {
                transaction = (schema.recreate_views)(transaction).await?;
            }
            if !pending.is_empty() && matches!(store, ControlStore::Sqlite(_)) {
                let violations;
                (transaction, violations) =
                    query(transaction, "PRAGMA foreign_key_check", vec![]).await?;
                if !violations.is_empty() {
                    return Err(ControlError::Schema(format!(
                        "migrating the control store to version {to} would break {} foreign key \
                         references; the store is unchanged",
                        violations.len()
                    )));
                }
            }
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}schema_version SET checksum = $1, applied_at = $2, version = $3",
                vec![
                    Parameter::Text(digest.clone()),
                    Parameter::Time(now),
                    Parameter::Integer(to),
                ],
            )
            .await?;
        }
    }
    (transaction, _) = query(
        transaction,
        &render(
            schema,
            store,
            "CREATE TABLE IF NOT EXISTS {prefix}schema_components (component TEXT PRIMARY KEY, \
             version BIGINT NOT NULL, checksum TEXT NOT NULL, applied_at {time} NOT NULL)",
        ),
        vec![],
    )
    .await?;
    for component in schema.components {
        (transaction, _) = query(
            transaction,
            "INSERT INTO {prefix}schema_components (component, version, checksum, applied_at) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (component) DO UPDATE SET \
             version = excluded.version, checksum = excluded.checksum, applied_at = excluded.applied_at \
             WHERE {prefix}schema_components.version <> excluded.version \
             OR {prefix}schema_components.checksum <> excluded.checksum",
            vec![
                Parameter::Text((*component).to_owned()),
                Parameter::Integer(version),
                Parameter::Text(digest.clone()),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    if postgres {
        for statement in schema.postgres_open_statements {
            (transaction, _) = query(transaction, statement, vec![]).await?;
        }
    }
    for statement in statements(schema.indexes) {
        (transaction, _) = query(transaction, &render(schema, store, statement), vec![]).await?;
    }
    commit(transaction).await
}
