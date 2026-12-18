//! Creating a control store or applying its pending migrations: the history first, then each component in order.

use uuid::Uuid;

use crate::migrations::_helpers::plan::{
    component_digest, component_plan, component_version, current_version, migration_plan,
};
use crate::migrations::_helpers::schema_text::{
    migration_sql, recorded_components, recorded_schema, render, statements,
};
use crate::migrations::constants::HISTORY_COMPLETE;
use crate::migrations::models::{Component, Migration, MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Create `schema` or apply its pending migrations in one transaction, then add any missing additive indexes.
pub(crate) async fn migrate_with(
    store: &ControlStore,
    schema: &Schema<'_>,
) -> Result<(), ControlError> {
    let postgres = matches!(store, ControlStore::Postgres(_));
    let transaction = begin(store, TransactionMode::Migrate).await?;
    let (transaction, recorded) = recorded_schema(store, transaction).await?;
    let history = migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        schema,
    )?;
    let mut transaction = query(
        transaction,
        &render(
            schema,
            store,
            "CREATE TABLE IF NOT EXISTS {prefix}schema_components (component TEXT PRIMARY KEY, \
             version BIGINT NOT NULL, checksum TEXT NOT NULL, applied_at {time} NOT NULL)",
        ),
        vec![],
    )
    .await?
    .0;
    match history {
        MigrationPlan::Current { .. } => {}
        MigrationPlan::Create { version } => {
            transaction = create_store(transaction, store, schema, version).await?;
        }
        MigrationPlan::Upgrade { from, to, .. } => {
            let unversioned = recorded
                .as_ref()
                .is_some_and(|(_, version)| version.is_none());
            transaction =
                upgrade_history(transaction, store, schema, (from, to, unversioned)).await?;
        }
    }
    transaction = upgrade_components(transaction, store, schema).await?;
    if postgres {
        for statement in schema.postgres_open_statements {
            (transaction, _) = query(transaction, statement, vec![]).await?;
        }
    }
    for component in schema.components {
        for statement in statements(component.indexes) {
            (transaction, _) =
                query(transaction, &render(schema, store, statement), vec![]).await?;
        }
    }
    commit(transaction).await
}

/// Create the history record at `version` and every component at its current version.
async fn create_store(
    mut transaction: ControlTransaction,
    store: &ControlStore,
    schema: &Schema<'_>,
    version: i64,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    (transaction, _) = query(transaction, &render(schema, store,
        "CREATE TABLE {prefix}schema_version (singleton BIGINT PRIMARY KEY CHECK (singleton = 1), \
         checksum TEXT NOT NULL, applied_at {time} NOT NULL, version BIGINT)"), vec![]).await?;
    (transaction, _) = query(
        transaction,
        "INSERT INTO {prefix}schema_version (singleton, checksum, applied_at, version) VALUES (1, $1, $2, $3)",
        vec![Parameter::Text(HISTORY_COMPLETE.to_owned()), Parameter::Time(now), Parameter::Integer(version)],
    )
    .await?;
    let postgres = matches!(store, ControlStore::Postgres(_));
    for component in schema.components {
        for statement in (component.leading_statements)(postgres) {
            (transaction, _) = query(transaction, &statement, vec![]).await?;
        }
        for statement in statements(component.schema) {
            (transaction, _) =
                query(transaction, &render(schema, store, statement), vec![]).await?;
        }
        let current = component_version(schema, component);
        transaction = record_component(transaction, component, current, postgres).await?;
    }
    (transaction, _) = query(transaction,
        "INSERT INTO {prefix}installation (singleton, installation_id, created_at) VALUES (1, $1, $2)",
        vec![Parameter::Id(Uuid::now_v7()), Parameter::Time(now)]).await?;
    Ok(transaction)
}

/// Apply the history's migrations from `from` to its last version `to`, which hands its checksum over to the components.
async fn upgrade_history(
    mut transaction: ControlTransaction,
    store: &ControlStore,
    schema: &Schema<'_>,
    (from, to, unversioned): (i64, i64, bool),
) -> Result<ControlTransaction, ControlError> {
    if unversioned {
        (transaction, _) = query(
            transaction,
            "ALTER TABLE {prefix}schema_version ADD COLUMN version BIGINT",
            vec![],
        )
        .await?;
    }
    let pending =
        &schema.migrations[usize::try_from(from - schema.baseline_version).unwrap_or(0)..];
    transaction = apply(transaction, store, schema, (pending, to)).await?;
    let now = transaction.now;
    (transaction, _) = query(
        transaction,
        "UPDATE {prefix}schema_version SET checksum = $1, applied_at = $2, version = $3",
        vec![
            Parameter::Text(HISTORY_COMPLETE.to_owned()),
            Parameter::Time(now),
            Parameter::Integer(to),
        ],
    )
    .await?;
    Ok(transaction)
}

/// Bring each component to its current version and record it, in creation order.
async fn upgrade_components(
    mut transaction: ControlTransaction,
    store: &ControlStore,
    schema: &Schema<'_>,
) -> Result<ControlTransaction, ControlError> {
    let postgres = matches!(store, ControlStore::Postgres(_));
    let recorded;
    (transaction, recorded) = recorded_components(store, transaction).await?;
    for component in schema.components {
        let row = recorded
            .get(component.name)
            .map(|(checksum, version)| (checksum.as_str(), *version));
        let MigrationPlan::Upgrade { from, to, .. } =
            component_plan(store, row, schema, component)?
        else {
            continue;
        };
        let pending =
            &component.migrations[usize::try_from(from - current_version(schema)).unwrap_or(0)..];
        transaction = apply(transaction, store, schema, (pending, to)).await?;
        transaction = record_component(transaction, component, to, postgres).await?;
    }
    Ok(transaction)
}

/// Run `pending` migrations, rebuild views when one changed them, and refuse a SQLite store they would leave with broken foreign keys.
async fn apply(
    mut transaction: ControlTransaction,
    store: &ControlStore,
    schema: &Schema<'_>,
    (pending, to): (&[Migration], i64),
) -> Result<ControlTransaction, ControlError> {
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
        (transaction, violations) = query(transaction, "PRAGMA foreign_key_check", vec![]).await?;
        if !violations.is_empty() {
            return Err(ControlError::Schema(format!(
                "migrating the control store to version {to} would break {} foreign key \
                 references; the store is unchanged",
                violations.len()
            )));
        }
    }
    Ok(transaction)
}

/// Record `component` at `version` with this build's checksum of it.
async fn record_component(
    transaction: ControlTransaction,
    component: &Component<'_>,
    version: i64,
    postgres: bool,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let (transaction, _) = query(
        transaction,
        "INSERT INTO {prefix}schema_components (component, version, checksum, applied_at) \
         VALUES ($1, $2, $3, $4) ON CONFLICT (component) DO UPDATE SET \
         version = excluded.version, checksum = excluded.checksum, applied_at = excluded.applied_at",
        vec![
            Parameter::Text(component.name.to_owned()),
            Parameter::Integer(version),
            Parameter::Text(component_digest(component, postgres)),
            Parameter::Time(now),
        ],
    )
    .await?;
    Ok(transaction)
}
