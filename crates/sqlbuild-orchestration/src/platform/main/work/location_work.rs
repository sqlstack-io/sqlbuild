//! Read one request and its durable result without persisting a derived pending/expired status.

use crate::platform::types::StoredLocationWork;
use uuid::Uuid;

use crate::platform::models::LocationWorkRecord;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn location_work(
    store: &ControlStore,
    request_id: Uuid,
) -> Result<Option<LocationWorkRecord>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, record) =
        read_location_work::<StoredLocationWork>(transaction, request_id).await?;
    commit(transaction).await?;
    Ok(record.map(|stored| stored.record))
}
