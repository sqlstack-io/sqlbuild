//! `replace_queued_retries`: a person's rerun takes over the nodes it selects from the queued automatic retries of the same chain of runs: a retry left with no nodes is cancelled, and one left with some builds only those.

use crate::run_core::runs::_helpers::lifecycle::retries::take_over_queued_retries;
use crate::run_core::runs::types::RunHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// A person's rerun takes over the nodes it selects from the queued automatic retries of the same chain of runs: a retry left with no nodes is cancelled, and one left with some builds only those.
pub(crate) async fn replace_queued_retries<H: RunHost>(
    transaction: ControlTransaction,
    rerun: &H::Request,
) -> Result<ControlTransaction, ControlError> {
    take_over_queued_retries::<H>(transaction, rerun).await
}
