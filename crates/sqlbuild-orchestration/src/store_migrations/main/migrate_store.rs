//! Schema creation and numbered migrations under the same lock used by all other control-plane writes.

use crate::store_migrations::_helpers::migration::{COMPONENTS, MIGRATIONS, sqlbuild_schema};
use dagnet_store::migrations::main::migrate::migrate;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Create the schema or apply this build's pending migrations in one transaction, then add any missing additive indexes.
pub async fn migrate_store(store: &ControlStore) -> Result<(), ControlError> {
    migrate(store, &sqlbuild_schema(MIGRATIONS, &COMPONENTS)).await
}
