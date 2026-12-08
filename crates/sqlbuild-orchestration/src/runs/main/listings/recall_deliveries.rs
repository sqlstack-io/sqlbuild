//! The worker invocations of a location target's finished runs that the server still holds, for the location to copy into the target's Recall store.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::run_output::models::RecallDeliveryInvocation;
use crate::runs::_helpers::recall_delivery::listing::{
    claimed_invocations, ended_runs, worker_claims,
};
use crate::runs::main::listings::runs_invocations::runs_invocations;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, TransactionMode};

/// Runs that ended at or after `since`, oldest first; each invocation once, with its earliest start. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too.
pub async fn recall_deliveries(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<Vec<RecallDeliveryInvocation>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, ended) = ended_runs(transaction, (location_id, target), since).await?;
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let (transaction, deliveries) =
        claimed_invocations(transaction, &worker_claims(&ended, &namespaces)).await?;
    commit(transaction).await?;
    Ok(deliveries)
}
