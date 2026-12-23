//! Refresh a worker's claim and report pending cancellation and node ownership.

use crate::liveness::models::Liveness;
use crate::run_core::lost_runs::models::StaleClaimTimeout;
use crate::run_core::runs::models::HeartbeatResponse;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

/// The worker identity is taken from its authenticated run token. Return whether cancellation is pending and the nodes the run still waits for.
pub async fn heartbeat_run(
    store: impl Into<Liveness>,
    claim: (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    store.into().heartbeat(claim, stale_claim_timeout).await
}
