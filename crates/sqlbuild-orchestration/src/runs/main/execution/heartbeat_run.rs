//! Refresh a worker's claim and report pending cancellation and node ownership.

use crate::liveness::models::Liveness;
use crate::lost_runs::models::StaleClaimTimeout;
use crate::worker::models::HeartbeatResponse;
use crate::store::errors::ControlError;
use uuid::Uuid;

/// The worker identity comes from its authenticated run token.
pub async fn heartbeat_run(
    store: impl Into<Liveness>,
    claim: (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    store.into().heartbeat(claim, stale_claim_timeout).await
}
