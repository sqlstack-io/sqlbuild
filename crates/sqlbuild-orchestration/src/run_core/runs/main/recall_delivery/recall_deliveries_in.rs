//! `recall_deliveries_in`: runs that ended at or after `since`, oldest first, each run's scheduler decisions after its worker's invocations, so a pass that stops early never holds the decisions alone; each invocation once, with its earliest start.

use crate::run_core::runs::_helpers::recall_delivery::listing::{
    claimed_invocations, ended_runs, scheduler_decisions, without_jit, worker_claims,
};
use crate::run_core::runs::constants::SCHEDULER_INVOCATION_PREFIX;
use crate::run_core::runs::models::RecallDeliveryInvocation;
use crate::run_core::runs::types::RunHost;
use chrono::{DateTime, Utc};
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// Runs that ended at or after `since`, oldest first, each run's scheduler decisions after its worker's invocations, so a pass that stops early never holds the decisions alone; each invocation once, with its earliest start. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too; a run's `scheduler/<run>` counts when it recorded a delivered decision.
pub(crate) async fn recall_deliveries_in<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    since: DateTime<Utc>,
) -> Result<(ControlTransaction, Vec<RecallDeliveryInvocation>), ControlError> {
    let transaction = without_jit(transaction).await?;
    let (transaction, ended) = ended_runs(transaction, (location_id, target), since).await?;
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let (transaction, mut deliveries) =
        claimed_invocations::<H>(transaction, &worker_claims(&ended, &namespaces)).await?;
    let (transaction, decisions) = scheduler_decisions(transaction, &ended).await?;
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
    Ok((transaction, deliveries))
}
