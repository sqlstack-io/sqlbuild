//! Whether each node's definition changed since its recorded build, and why.

use crate::snapshots::models::SnapshotNode;
use crate::warehouse_metadata::_helpers::node_status::{self, RecordedBuild};
use crate::warehouse_metadata::models::DefinitionEvidence;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Whether each node's definition changed since its recorded build, and why.
#[inline]
pub(crate) async fn definition_evidences(
    transaction: ControlTransaction,
    builds: &[(&SnapshotNode, Option<&RecordedBuild>)],
) -> Result<(ControlTransaction, Vec<DefinitionEvidence>), ControlError> {
    node_status::definition_evidences(transaction, builds).await
}
