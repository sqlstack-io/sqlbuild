//! Current declarations and runtime state are read in one consistent transaction.

use uuid::Uuid;

use crate::declarations::models::TriggerRecord;
use dagnet_server::declarations::main::triggers_in::triggers_in;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn list_triggers(
    store: &ControlStore,
    location_id: Uuid,
    target: &str,
) -> Result<Vec<TriggerRecord>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, triggers) = triggers_in(transaction, (location_id, target)).await?;
    commit(transaction).await?;
    Ok(triggers)
}
