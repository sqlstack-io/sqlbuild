//! What a worker's start line says about the warehouses it builds on.

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::warehouses::{launch_words, launched_run_warehouses};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The words run `run_id`'s start line adds, such as ` on TRANSFORM_WH`, from its request and snapshot.
pub(crate) async fn launched_run_words(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, String), ControlError> {
    let (transaction, warehouses) = launched_run_warehouses(transaction, run_id).await?;
    Ok((transaction, launch_words(&warehouses)))
}
