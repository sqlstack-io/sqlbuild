//! Schema creation and numbered migrations under the same lock as every other write.

use crate::migrations::_helpers::run::migrate_with;
use crate::migrations::models::Schema;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Create `schema` or apply its pending migrations in one transaction, then add any missing additive indexes.
pub async fn migrate(store: &ControlStore, schema: &Schema<'_>) -> Result<(), ControlError> {
    migrate_with(store, schema).await
}
