//! Every target with a current publication, at a location that isn't archived, with the adapter its connection names.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::snapshots::_helpers::published_listing::published_connections;
use crate::snapshots::constants::CONNECTION_DOCUMENT;
use crate::snapshots::models::CurrentTarget;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// Ordered by location name, then target.
pub(crate) async fn current_targets(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<CurrentTarget>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT l.location_id,l.name,c.target,c.snapshot_id FROM sqb_current_snapshots c \
         JOIN sqb_locations l ON l.location_id=c.location_id WHERE l.archived_at IS NULL \
         ORDER BY l.name,c.target",
        Vec::new(),
    )
    .await?;
    let (transaction, adapters): (ControlTransaction, BTreeMap<Uuid, String>) =
        current_adapters(transaction).await?;
    let id = |value: &serde_json::Value| -> Result<Uuid, ControlError> {
        serde_json::from_value(value.clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))
    };
    let targets: Vec<CurrentTarget> = rows
        .iter()
        .map(|row| {
            let snapshot_id = id(&row["snapshot_id"])?;
            Ok(CurrentTarget {
                location_id: id(&row["location_id"])?,
                name: row["name"].as_str().unwrap_or_default().to_owned(),
                target: row["target"].as_str().unwrap_or_default().to_owned(),
                snapshot_id,
                adapter: adapters.get(&snapshot_id).cloned(),
            })
        })
        .collect::<Result<_, ControlError>>()?;
    Ok((transaction, targets))
}

/// Keyed by snapshot, for locations not archived; a publication without a connection document has no entry.
async fn current_adapters(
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
