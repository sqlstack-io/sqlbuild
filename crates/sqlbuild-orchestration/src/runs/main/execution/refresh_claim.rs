//! Heartbeats update only liveness; recovery is a durable transition in that same transaction.

use crate::run_core::runs::types::RunChangeKind;
use serde_json::json;
use uuid::Uuid;

use crate::run_core::lost_runs::models::StaleClaimTimeout;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::takeovers::granted_takeovers;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::worker::models::HeartbeatResponse;
use dagnet_server::runs::main::claims::waiting_nodes::waiting_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// Refresh the authenticated worker's claim at the first attempt's database time and return pending cancellation and node waits.
pub(crate) async fn refresh_claim(
    (store, reads): (&ControlStore, &ControlStore),
    (run_id, claim_id): (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    #[cfg(test)]
    let received = dagnet_store::store::testing::database_clock();
    #[cfg(not(test))]
    let received = None;
    let (mut transaction, cancelled) =
        dagnet_server::runs::main::liveness::refresh_claim::refresh_claim(
            (store, reads),
            (run_id, claim_id),
            received,
            recovered,
        )
        .await?;
    let waiting;
    (transaction, waiting) = waiting_nodes(transaction, run_id).await?;
    let takeovers;
    (transaction, takeovers) = granted_takeovers::<crate::runs::models::RunChange>(
        transaction,
        (run_id, claim_id, stale_claim_timeout),
        &waiting,
    )
    .await?;
    commit(transaction).await?;
    Ok(HeartbeatResponse {
        cancel_requested: cancelled,
        waiting_nodes: waiting,
        takeovers,
    })
}

async fn recovered(
    transaction: dagnet_store::store::models::ControlTransaction,
    (run_id, claim_id): (Uuid, Uuid),
    event_id: Uuid,
) -> Result<(dagnet_store::store::models::ControlTransaction, i64), ControlError> {
    let request = RunChangeRequest {
        event_id,
        run_id,
        claim_id: Some(claim_id),
        change: RunChange::Recovered,
    };
    append_run_event::<crate::runs::models::SqlRunHost>(
        transaction,
        (run_id, request.event_id),
        request.change.event_type(),
        json!({"change": request}),
    )
    .await
}
