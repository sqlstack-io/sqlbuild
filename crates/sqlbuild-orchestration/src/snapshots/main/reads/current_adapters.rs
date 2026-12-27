//! The current adapter for each published snapshot.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::snapshots::_helpers::published_listing::published_connections;
use crate::snapshots::constants::CONNECTION_DOCUMENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// Keyed by snapshot, for locations not archived; a publication without a connection document has no entry.
pub(crate) async fn current_adapters(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, BTreeMap<Uuid, String>), ControlError> {
    let body = transaction.hex_column("b.body");
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT d.snapshot_id, {body} AS body FROM sqb_current_snapshots c \
             JOIN sqb_locations l ON l.location_id=c.location_id \
             JOIN sqb_snapshot_documents d ON d.snapshot_id=c.snapshot_id \
             JOIN sqb_documents b ON b.document_hash=d.document_hash \
             WHERE l.archived_at IS NULL AND d.kind='{CONNECTION_DOCUMENT}'"
        ),
        Vec::new(),
    )
    .await?;
    let adapters: BTreeMap<Uuid, String> = published_connections(rows)?
        .into_iter()
        .map(|(snapshot_id, connection)| (snapshot_id, connection.adapter))
        .collect();
    Ok((transaction, adapters))
}
