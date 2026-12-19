//! Creating a control store or applying its pending migrations, with the migration list as a parameter.

use uuid::Uuid;

use crate::store_migrations::_helpers::migration::{
    migration_plan, migration_sql, recorded_schema, render, schema_digest, statements,
};
use crate::store_migrations::_helpers::recall_schema::{recall_schema, recreate_recall_views};
use crate::store_migrations::_helpers::source_links::allow_legacy_writes;
use crate::store_migrations::constants::{BASELINE_VERSION, SCHEMA_COMPONENTS};
use crate::store_migrations::constants::{INDEXES, SCHEMA};
use crate::store_migrations::models::{StoreMigration, StoreMigrationPlan};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// `migrate_store` with the migrations `migrations` in place of this build's.
pub(crate) async fn migrate_with(
    store: &ControlStore,
    migrations: &[StoreMigration],
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Migrate).await?;
    let (mut transaction, recorded) = recorded_schema(store, transaction).await?;
    let plan = migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        migrations,
    )?;
    let digest = schema_digest(store);
    let now = transaction.now;
    let version = match plan {
        StoreMigrationPlan::Current { version } | StoreMigrationPlan::Create { version } => version,
        StoreMigrationPlan::Upgrade { to, .. } => to,
    };
    match plan {
        StoreMigrationPlan::Current { .. } => {}
        StoreMigrationPlan::Create { version } => {
            (transaction, _) = query(transaction, &render(store,
                "CREATE TABLE {prefix}schema_version (singleton BIGINT PRIMARY KEY CHECK (singleton = 1), \
                 checksum TEXT NOT NULL, applied_at {time} NOT NULL, version BIGINT)"), vec![]).await?;
            for statement in recall_schema(store) {
                (transaction, _) = query(transaction, &statement, vec![]).await?;
            }
            for statement in statements(SCHEMA) {
                (transaction, _) = query(transaction, &render(store, statement), vec![]).await?;
            }
            transaction = allow_legacy_writes(transaction).await?;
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
        StoreMigrationPlan::Upgrade { from, to, .. } => {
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
            let pending = &migrations[usize::try_from(from - BASELINE_VERSION).unwrap_or(0)..];
            for migration in pending {
                let sql = migration_sql(store, migration);
                for statement in statements(&sql) {
                    (transaction, _) = query(transaction, statement, vec![]).await?;
                }
                if let Some(step) = migration.step {
                    transaction = step(transaction).await?;
                }
            }
            if pending
                .iter()
                .any(|migration| migration.rebuilds_recall_views)
            {
                transaction = recreate_recall_views(transaction).await?;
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
            store,
            "CREATE TABLE IF NOT EXISTS {prefix}schema_components (component TEXT PRIMARY KEY, \
             version BIGINT NOT NULL, checksum TEXT NOT NULL, applied_at {time} NOT NULL)",
        ),
        vec![],
    )
    .await?;
    for component in SCHEMA_COMPONENTS {
        (transaction, _) = query(
            transaction,
            "INSERT INTO {prefix}schema_components (component, version, checksum, applied_at) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (component) DO UPDATE SET \
             version = excluded.version, checksum = excluded.checksum, applied_at = excluded.applied_at \
             WHERE {prefix}schema_components.version <> excluded.version \
             OR {prefix}schema_components.checksum <> excluded.checksum",
            vec![
                Parameter::Text(component.to_owned()),
                Parameter::Integer(version),
                Parameter::Text(digest.clone()),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    if transaction.is_postgres() {
        (transaction, _) = query(
            transaction,
            "CREATE INDEX IF NOT EXISTS {prefix}recall_storage ON recall_events(storage_id)",
            vec![],
        )
        .await?;
    }
    for statement in statements(INDEXES) {
        (transaction, _) = query(transaction, &render(store, statement), vec![]).await?;
    }
    commit(transaction).await
}
