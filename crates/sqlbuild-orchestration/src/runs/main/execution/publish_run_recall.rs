//! A worker's complete Recall batch and active-claim check share one transaction.

use sqlbuild_recall::store::models::InsertOutcome;
use uuid::Uuid;

use crate::run_output::models::RecallBatch;
use crate::runs::_helpers::lifecycle::output::{claim_envelope, worker_invocation_envelope};
use crate::runs::_helpers::lifecycle::recall::{append_records, claim_record};
use crate::runs::constants::{RECALL_BATCH_ROWS, RECALL_INVOCATION_ID_BYTES};
use dagnet_server::changes::models::Change;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn publish_run_recall(
    store: &ControlStore,
    identity: (Uuid, Uuid),
    batch: &RecallBatch,
) -> Result<InsertOutcome, ControlError> {
    if batch.invocation_id.trim().is_empty()
        || batch.invocation_id.len() > RECALL_INVOCATION_ID_BYTES
        || batch.records.len() > RECALL_BATCH_ROWS
    {
        return Err(ControlError::Invalid(
            "invalid Recall invocation or batch size".into(),
        ));
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, (claim, command)) =
        claim_envelope(transaction, identity, !batch.records.is_empty()).await?;
    let envelope = worker_invocation_envelope(claim, &batch.invocation_id);
    let rows = batch
        .records
        .iter()
        .map(|record| claim_record((&envelope, command), record))
        .collect::<Result<Vec<_>, _>>()?;
    let (mut transaction, result) = append_records(transaction, &envelope, &rows).await?;
    if !rows.is_empty() && !transaction.is_postgres() {
        transaction.changes.insert(Change::RunProgress(identity.0));
    }
    commit(transaction).await?;
    Ok(result)
}
