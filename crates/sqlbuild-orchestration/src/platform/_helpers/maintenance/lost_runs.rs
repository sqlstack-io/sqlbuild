//! Runs whose log retention deletes before the target's Recall store holds them, recorded once each so the gap in the store is known.

use std::collections::BTreeSet;

use chrono::TimeDelta;
use uuid::Uuid;

use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::models::ExpiredClaim;
use crate::platform::types::PlatformEvent;
use dagnet_server::recall_delivery::main::lost_runs::lost_runs;
use dagnet_server::recall_delivery::models::ExpiredRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Record each expired run of a target that copies Recall to its own store and that no delivery report shows its store held, as DagNet finds them from the target's reports.
pub(crate) async fn record_lost_runs(
    transaction: ControlTransaction,
    expired: &[ExpiredClaim],
    kept: TimeDelta,
) -> Result<ControlTransaction, ControlError> {
    let delivering: Vec<&ExpiredClaim> = expired
        .iter()
        .filter(|claim| claim.delivering == 1)
        .collect();
    let runs: Vec<ExpiredRun> = delivering
        .iter()
        .map(|claim| ExpiredRun {
            location_id: claim.location_id,
            target: claim.target.clone(),
            run_id: claim.run_id,
            job_key: claim.job_key.clone().unwrap_or_default(),
            ended_at: claim.ended_at,
        })
        .collect();
    let (mut transaction, lost) = lost_runs(transaction, &runs, kept).await?;
    let lost: BTreeSet<Uuid> = lost.into_iter().map(|run| run.run_id).collect();
    for claim in delivering
        .into_iter()
        .filter(|claim| lost.contains(&claim.run_id))
    {
        let lost = PlatformEvent::RecallRunLost {
            location_id: claim.location_id,
            target: claim.target.clone(),
            run_id: claim.run_id,
            job_key: claim.job_key.clone(),
            ended_at: claim.ended_at,
        };
        transaction = record_trigger_problem(transaction, (lost, None, None)).await?;
    }
    Ok(transaction)
}
