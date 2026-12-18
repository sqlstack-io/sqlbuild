//! What opening a control store would do to its schema, without changing it.

use crate::migrations::_helpers::plan::migration_plan;
use crate::migrations::_helpers::schema_text::recorded_schema;
use crate::migrations::models::{MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, TransactionMode};

/// The schema change `migrate` would make to `store` for `schema`, or why it would refuse the store.
pub async fn plan_migration(
    store: &ControlStore,
    schema: &Schema<'_>,
) -> Result<MigrationPlan, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, recorded) = recorded_schema(store, transaction).await?;
    commit(transaction).await?;
    migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        schema,
    )
}
