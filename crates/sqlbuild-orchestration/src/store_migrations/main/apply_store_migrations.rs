//! The explicit store migration `sqb server migrate` runs.

use crate::store_migrations::_helpers::migration::{COMPONENTS, MIGRATIONS, sqlbuild_schema};
use dagnet_store::migrations::main::apply_migrations::apply_migrations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Migrate the store as `migrate_store` does, but fail when an index built without blocking writes could not be built.
pub async fn apply_store_migrations(store: &ControlStore) -> Result<(), ControlError> {
    apply_migrations(store, &sqlbuild_schema(MIGRATIONS, &COMPONENTS)).await
}
