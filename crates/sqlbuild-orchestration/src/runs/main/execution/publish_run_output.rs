//! Exact-byte Recall output is namespaced by the authenticated physical claim, never a body ID.

use sqlbuild_recall::records::models::OutputChunk;
use uuid::Uuid;

use crate::run_output::models::OutputPublication;
use crate::runs::_helpers::lifecycle::output::{claim_envelope, output_rows};
use crate::store_recall::main::append_worker_records::append_worker_records;
use dagnet_server::changes::models::Change;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// The active-claim check and the complete batch commit share a serialized write transaction.
pub async fn publish_run_output(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    chunks: &[OutputChunk],
) -> Result<OutputPublication, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, (envelope, _)) =
        claim_envelope(transaction, (run_id, claim_id), false).await?;
    let rows = output_rows(&envelope, chunks)?;
    let (mut transaction, outcomes) = append_worker_records(transaction, &envelope, &rows).await?;
    let mut published = OutputPublication::default();
    for outcome in outcomes {
        if outcome.inserted {
            published.inserted += 1;
        } else if outcome.conflict.is_some() {
            published.conflicts += 1;
        } else {
            published.duplicates += 1;
        }
    }
    if published.inserted > 0 || published.conflicts > 0 {
        transaction.changes.insert(Change::RunProgress(run_id));
    }
    commit(transaction).await?;
    Ok(published)
}
