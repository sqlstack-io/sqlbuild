//! The worker invocations of a location target's finished runs, and the scheduler's decisions about them, that the server still holds, for the location to copy into the target's Recall store.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_core::runs::main::recall_delivery::recall_deliveries_in::recall_deliveries_in;
use crate::run_core::runs::models::RecallDeliveryInvocation;
use crate::runs::models::SqlRunHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Runs that ended at or after `since`, oldest first, each run's scheduler decisions after its worker's invocations.
pub async fn recall_deliveries(
    store: &ControlStore,
    scope: (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<Vec<RecallDeliveryInvocation>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, deliveries) =
        recall_deliveries_in::<SqlRunHost>(transaction, scope, since).await?;
    commit(transaction).await?;
    Ok(deliveries)
}
