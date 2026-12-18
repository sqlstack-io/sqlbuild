//! Schema creation and numbered migrations under the same lock used by all other control-plane writes.

use crate::store_migrations::_helpers::migration::MIGRATIONS;
use crate::store_migrations::_helpers::migration_run::migrate_with;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Create the schema or apply this build's pending migrations in one transaction, then add any missing additive indexes.
pub async fn migrate_store(store: &ControlStore) -> Result<(), ControlError> {
    migrate_with(store, MIGRATIONS).await
}
