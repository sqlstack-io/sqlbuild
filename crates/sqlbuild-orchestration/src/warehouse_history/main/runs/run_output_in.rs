//! A run's captured output and error text from Recall, read in the caller's transaction.

use dagnet_server::evidence::models::RunRecallScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

use crate::warehouse_history::_helpers::run_recall;
use crate::warehouse_history::models::RunOutput;

/// `scope`'s output lines and errors, oldest first.
pub(crate) async fn run_output_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
) -> Result<(ControlTransaction, RunOutput), ControlError> {
    run_recall::run_output_in(transaction, scope).await
}
