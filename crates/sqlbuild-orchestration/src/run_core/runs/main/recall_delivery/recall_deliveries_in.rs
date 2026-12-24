//! `recall_deliveries_in`: one page of a window of a target's finished runs, oldest first, each run's scheduler decisions after its worker's invocations, and where the next page starts.

use chrono::{DateTime, Utc};

use crate::run_core::runs::_helpers::recall_delivery::listing::{
    claimed_invocations, ended_runs, scheduler_decisions, without_jit, worker_claims,
};
use crate::run_core::runs::_helpers::recall_delivery::windows::{EndedRange, listed_ranges};
use crate::run_core::runs::constants::SCHEDULER_INVOCATION_PREFIX;
use crate::run_core::runs::models::{
    RecallDeliveryRunCursor, RecallDeliveryRunsPage, RecallDeliveryWindow,
};
use crate::run_core::runs::types::RunHost;
use dagnet_server::evidence::main::runs_invocations::runs_invocations;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// One page of the runs in `window`, oldest first with ties by run ID, its rolling windows fixed by when its first page was read, each run's scheduler decisions after its worker's invocations, so a pass that stops early never holds the decisions alone; each invocation once, with its start; and the run the next page starts after, when the window holds more than its limit. An invocation counts when any of its rows remains, so one whose worker never wrote its invocations row is listed too; a run's `scheduler/<run>` counts when it recorded a delivered decision.
pub(crate) async fn recall_deliveries_in<H: RunHost>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    window: &RecallDeliveryWindow,
) -> Result<(ControlTransaction, RecallDeliveryRunsPage), ControlError> {
    let transaction = without_jit(transaction).await?;
    let listed_at: DateTime<Utc> = window
        .after
        .map_or(transaction.now, |after| after.listed_at);
    let ranges: Vec<EndedRange> = listed_ranges(listed_at, window.since, window.run_log_days);
    let (transaction, mut ended) =
        ended_runs(transaction, (location_id, target), (&ranges, window)).await?;
    let next: Option<RecallDeliveryRunCursor> = window
        .limit
        .filter(|limit| ended.len() > *limit)
        .and_then(|limit| {
            ended.truncate(limit);
            ended
                .last()
                .map(|(run_id, ended_at)| RecallDeliveryRunCursor {
                    ended_at: *ended_at,
                    run_id: *run_id,
                    listed_at,
                })
        });
    let run_ids: Vec<Uuid> = ended.iter().map(|(run_id, _)| *run_id).collect();
    let (transaction, namespaces) = runs_invocations(transaction, &run_ids).await?;
    let (transaction, mut invocations) =
        claimed_invocations::<H>(transaction, &worker_claims(&ended, &namespaces)).await?;
    let (transaction, decisions) = scheduler_decisions(transaction, &ended).await?;
    invocations.extend(decisions);
    invocations.sort_by_key(|delivery| {
        (
            delivery.run_ended_at,
            delivery.run_id,
            delivery
                .invocation_id
                .starts_with(SCHEDULER_INVOCATION_PREFIX),
            delivery.invocation_id.clone(),
        )
    });
    Ok((
        transaction,
        RecallDeliveryRunsPage {
            invocations,
            next,
            run_log_days: window.run_log_days,
        },
    ))
}
