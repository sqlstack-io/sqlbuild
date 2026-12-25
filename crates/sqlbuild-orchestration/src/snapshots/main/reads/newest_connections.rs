//! The connection settings of a target's newest publications, with the warehouse each of their jobs builds on.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::snapshots::_helpers::published_listing::{job_warehouses, published_connections};
use crate::snapshots::constants::{CONNECTION_DOCUMENT, JOBS_DOCUMENT};
use crate::snapshots::models::ConnectionDetails;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The connection settings of the target's newest `$3` publications in `scope` (`$1` location, `$2` target), by snapshot; none for one that published none.
pub(crate) async fn newest_connections(
    transaction: ControlTransaction,
    scope: Vec<Parameter>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, ConnectionDetails>), ControlError> {
    let body = transaction.hex_column("b.body");
    let (transaction, connected) = query(transaction,
        &format!("SELECT d.snapshot_id, {} AS body FROM sqb_snapshot_documents d JOIN sqb_documents b \
         ON b.document_hash=d.document_hash WHERE d.kind='{CONNECTION_DOCUMENT}' AND d.snapshot_id IN \
         (SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 \
           ORDER BY s.generation DESC LIMIT $3)", body),
        scope.clone()).await?;
    let newest = "SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 \
         ORDER BY s.generation DESC LIMIT $3";
    let (transaction, jobs_documents) = query(
        transaction,
        &format!(
            "SELECT d.snapshot_id, d.document_hash FROM sqb_snapshot_documents d \
         WHERE d.kind='{JOBS_DOCUMENT}' AND d.snapshot_id IN ({newest})"
        ),
        scope.clone(),
    )
    .await?;
    let (transaction, jobs_bodies) = query(transaction,
        &format!("SELECT b.document_hash, {body} AS body FROM sqb_documents b WHERE b.document_hash IN \
         (SELECT d.document_hash FROM sqb_snapshot_documents d WHERE d.kind='{JOBS_DOCUMENT}' AND d.snapshot_id IN ({newest}))"),
        scope).await?;
    let connections = job_warehouses(
        published_connections(connected)?,
        (jobs_documents, jobs_bodies),
    )?;
    Ok((transaction, connections))
}
