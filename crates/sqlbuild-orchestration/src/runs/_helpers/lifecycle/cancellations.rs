use crate::runs::models::{RunChange, RunChangeRequest, RunRecord};
use dagnet_server::runs::main::liveness::cancellations::cancellations;
use dagnet_server::runs::main::liveness::stopping_until::stopping_until;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
impl dagnet_server::runs::types::StopEvent for RunChangeRequest {
    fn cancellation(self) -> Option<(Uuid, (String, String, bool))> {
        match self.change {
            RunChange::CancelRequested { actor, reason } => {
                Some((self.run_id, (actor, reason, false)))
            }
            RunChange::ForceCancelRequested { actor, reason } => {
                Some((self.run_id, (actor, reason, true)))
            }
            _ => None,
        }
    }
    fn stopping(self) -> Option<(String, u32)> {
        match self.change {
            RunChange::NodeStopping {
                node_key,
                grace_seconds,
            } => Some((node_key, grace_seconds)),
            _ => None,
        }
    }
}
/// Fill in who cancelled each run asked to cancel, and why.
pub(crate) async fn with_cancellations(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let asked: Vec<Uuid> = runs
        .iter()
        .filter(|run| run.cancel_requested_at.is_some())
        .map(|run| run.run_id)
        .collect();
    if asked.is_empty() {
        return Ok(transaction);
    }
    let (transaction, mut found) = cancellations::<RunChangeRequest>(transaction, &asked).await?;
    let (transaction, mut stopping) =
        stopping_until::<RunChangeRequest>(transaction, &asked).await?;
    for run in runs.iter_mut() {
        run.stopping_until = stopping.remove(&run.run_id);
        if let Some(cancellation) = found.remove(&run.run_id) {
            run.cancelled_by = Some(cancellation.actor);
            run.canceller_name = cancellation.name;
            run.cancel_reason = Some(cancellation.reason);
            run.cancel_forced = cancellation.forced;
        }
    }
    Ok(transaction)
}
