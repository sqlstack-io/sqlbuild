//! A run's Recall invocations: its scheduler's and, once claimed, its worker's; claim evidence outlives terminal publication.

use uuid::Uuid;

use crate::runs::main::listings::runs_invocations::runs_invocations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// `scheduler/<run>`, then `worker/<claim>` when the scheduler recorded a claim.
pub(crate) async fn run_invocations(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<String>), ControlError> {
    let (transaction, mut namespaces) = runs_invocations(transaction, &[run_id]).await?;
    Ok((transaction, namespaces.remove(&run_id).unwrap_or_default()))
}
