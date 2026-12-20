//! Each node's newest run attempt in a target.

use std::collections::HashMap;

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::catalog_nodes;
use crate::warehouse_metadata::models::CatalogNodeOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each node's newest run attempt in a target.
#[inline]
pub(crate) async fn latest_attempts(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, HashMap<String, CatalogNodeOutcome>), ControlError> {
    catalog_nodes::latest_attempts(transaction, scope).await
}
