//! What opening a control store would do to its schema, without changing it.

use crate::migrations::_helpers::plan::{component_plan, component_version, migration_plan};
use crate::migrations::_helpers::schema_text::{recorded_components, recorded_schema};
use crate::migrations::models::{MigrationPlan, Schema, StorePlan};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, TransactionMode};

/// The schema changes `migrate` would make to `store` for `schema`, or why it would refuse the store.
pub async fn plan_migration(
    store: &ControlStore,
    schema: &Schema<'_>,
) -> Result<StorePlan, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, recorded) = recorded_schema(store, transaction).await?;
    let (transaction, components) = recorded_components(store, transaction).await?;
    commit(transaction).await?;
    let history = migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        schema,
    )?;
    let mut plans = Vec::with_capacity(schema.components.len());
    for component in schema.components {
        let plan = if matches!(history, MigrationPlan::Create { .. }) {
            MigrationPlan::Create {
                version: component_version(schema, component),
            }
        } else {
            let row = components
                .get(component.name)
                .map(|(checksum, version)| (checksum.as_str(), *version));
            component_plan(store, row, schema, component)?
        };
        plans.push((component.name, plan));
    }
    Ok(StorePlan {
        history,
        components: plans,
    })
}
