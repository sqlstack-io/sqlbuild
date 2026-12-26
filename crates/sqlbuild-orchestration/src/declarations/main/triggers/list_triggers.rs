//! Current declarations and runtime state are read in one consistent transaction.

use uuid::Uuid;

use crate::declarations::models::TriggerRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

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

/// The target's current triggers with their state, by name.
async fn triggers_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<TriggerRecord>), ControlError> {
    query_records(transaction,
        "SELECT t.trigger_id, t.name, t.job_key, t.definition_json, s.status, s.last_tick_for, s.next_due_at \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         WHERE t.location_id=$1 AND t.target=$2 AND t.removed_in_snapshot_id IS NULL ORDER BY t.name",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await
}
