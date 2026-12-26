//! Targets whose Recall delivery needs attention and targets that lost runs before their store held them, read by DagNet from each target's own delivery reports and recorded losses.

use chrono::TimeDelta;

use crate::platform::models::{LocationFact, RecallBacklog, RecallLoss};
use crate::runs::models::RunLogRetention;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Every target whose finished runs waited too long for its store, or whose passes keep failing, as a location problem; one whose oldest waiting run is halfway to its prune date is `recall_prune_soon`.
pub(crate) async fn recall_backlogs(
    transaction: ControlTransaction,
    retention: RunLogRetention,
) -> Result<(ControlTransaction, Vec<RecallBacklog>), ControlError> {
    let kept = TimeDelta::days(i64::from(retention.days()));
    let (transaction, backlogs) =
        dagnet_server::recall_delivery::main::recall_backlogs::recall_backlogs(transaction, kept)
            .await?;
    let backlogs: Vec<RecallBacklog> = backlogs
        .into_iter()
        .map(|backlog| {
            let fact = if backlog.prune_soon {
                LocationFact::RecallPruneSoon
            } else {
                LocationFact::RecallBacklog
            };
            RecallBacklog {
                location_id: backlog.location_id,
                location_name: backlog.location_name,
                target: backlog.target,
                missing: backlog.missing,
                oldest_missing_at: backlog.oldest_missing_at,
                failing_since: backlog.failing_since,
                error: backlog.error,
                reported_at: backlog.reported_at,
                prunes_at: backlog.prunes_at,
                fact,
                tier: fact.problem_tier(),
            }
        })
        .collect();
    Ok((transaction, backlogs))
}

/// Each target's runs recorded as deleted before its Recall store held them, while the records are kept; an archived location's are dropped.
pub(crate) async fn recall_losses(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<RecallLoss>), ControlError> {
    let (transaction, losses) =
        dagnet_server::recall_delivery::main::recall_losses::recall_losses(transaction).await?;
    let losses: Vec<RecallLoss> = losses
        .into_iter()
        .map(|loss| RecallLoss {
            location_id: loss.location_id,
            location_name: loss.location_name,
            target: loss.target,
            runs: loss.runs,
            latest_ended_at: loss.latest_ended_at,
            tier: LocationFact::RecallRunsLost.problem_tier(),
        })
        .collect();
    Ok((transaction, losses))
}
