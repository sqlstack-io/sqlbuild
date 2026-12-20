//! What opening a control store would do to its schema, without changing it.

use crate::store_migrations::_helpers::migration::{COMPONENTS, MIGRATIONS, sqlbuild_schema};
use dagnet_store::migrations::main::plan_migration::plan_migration;
use dagnet_store::migrations::models::StorePlan;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The schema change `migrate_store` would make to `store`, or why it would refuse the store.
pub async fn plan_store_migration(store: &ControlStore) -> Result<StorePlan, ControlError> {
    plan_migration(store, &sqlbuild_schema(MIGRATIONS, &COMPONENTS)).await
}
