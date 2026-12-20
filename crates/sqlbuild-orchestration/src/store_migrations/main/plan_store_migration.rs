//! What opening a control store would do to its schema, without changing it.

use crate::store_migrations::_helpers::migration::{MIGRATIONS, migration_plan, recorded_schema};
use crate::store_migrations::models::StoreMigrationPlan;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// The schema change `migrate_store` would make to `store`, or why it would refuse the store.
pub async fn plan_store_migration(
    store: &ControlStore,
) -> Result<StoreMigrationPlan, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, recorded) = recorded_schema(store, transaction).await?;
    commit(transaction).await?;
    migration_plan(
        store,
        recorded
            .as_ref()
            .map(|(checksum, version)| (checksum.as_str(), *version)),
        MIGRATIONS,
    )
}
