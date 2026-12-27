//! Reconcile publication identity without reading node definitions, source bodies or documents.

use uuid::Uuid;

use dagnet_server::platform::models::SnapshotRecord;
use dagnet_server::snapshots::main::read_current_record::read_current_record;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn current_snapshot_record(
    store: &ControlStore,
    location_id: Uuid,
    target: &str,
) -> Result<Option<SnapshotRecord>, ControlError> {
    let (transaction, record) = read_current_record(
        begin(store, TransactionMode::Read).await?,
        (location_id, target),
    )
    .await?;
    commit(transaction).await?;
    Ok(record)
}
