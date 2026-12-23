//! Who cancelled a listed run, why, and until when its steps are stopping.

use crate::run_core::runs::types::{ChangeRequestFields, RunRecordFields};
use dagnet_server::runs::main::liveness::cancellations::cancellations;
use dagnet_server::runs::main::liveness::stopping_until::stopping_until;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
/// Fill in who cancelled each run asked to cancel, and why.
pub(crate) async fn with_cancellations<Q: ChangeRequestFields, R: RunRecordFields>(
    transaction: ControlTransaction,
    runs: &mut [R],
) -> Result<ControlTransaction, ControlError> {
    let asked: Vec<Uuid> = runs
        .iter()
        .filter(|run| run.cancel_requested())
        .map(RunRecordFields::run_id)
        .collect();
    if asked.is_empty() {
        return Ok(transaction);
    }
    let (transaction, mut found) = cancellations::<Q>(transaction, &asked).await?;
    let (transaction, mut stopping) = stopping_until::<Q>(transaction, &asked).await?;
    for run in runs.iter_mut() {
        let run_id: Uuid = run.run_id();
        run.set_cancellation(stopping.remove(&run_id), found.remove(&run_id));
    }
    Ok(transaction)
}
