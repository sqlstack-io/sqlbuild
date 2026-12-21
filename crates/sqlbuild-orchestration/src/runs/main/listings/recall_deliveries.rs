//! The worker invocations of a location target's finished runs, and the scheduler's decisions about them, that the server still holds, for the location to copy into the target's Recall store.

use chrono::{DateTime, Utc};
use sqlbuild_recall::records::constants::SCHEDULER_INVOCATION_PREFIX;
use uuid::Uuid;

use crate::run_output::models::RecallDeliveryInvocation;
use crate::runs::_helpers::recall_delivery::listing::{
    claimed_invocations, ended_runs, scheduler_decisions, worker_claims,
};
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Runs that ended at or after `since`, oldest first, each run's scheduler decisions after its worker's invocations, so a pass that stops early never holds the decisions alone; each invocation once, with its earliest start. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too; a run's `scheduler/<run>` counts when it recorded a delivered decision.
pub async fn recall_deliveries(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<Vec<RecallDeliveryInvocation>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, ended) = ended_runs(transaction, (location_id, target), since).await?;
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let (transaction, mut deliveries) =
        claimed_invocations(transaction, &worker_claims(&ended, &namespaces)).await?;
    let (transaction, decisions) = scheduler_decisions(transaction, &ended).await?;
    commit(transaction).await?;
    deliveries.extend(decisions);
    deliveries.sort_by_key(|delivery| {
        (
            delivery.run_ended_at,
            delivery
                .invocation_id
                .starts_with(SCHEDULER_INVOCATION_PREFIX),
            delivery.invocation_id.clone(),
        )
    });
    Ok(deliveries)
}
