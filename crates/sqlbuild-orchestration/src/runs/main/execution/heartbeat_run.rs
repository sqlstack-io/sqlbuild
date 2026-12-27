//! Refresh a worker's claim and report pending cancellation and node ownership.

use dagnet_server::health::models::Liveness;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::models::HeartbeatResponse;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

/// The worker identity is taken from its authenticated run token. Return whether cancellation is pending and the nodes the run still waits for.
pub async fn heartbeat_run(
    store: impl Into<Liveness>,
    claim: (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    store
        .into()
        .heartbeat::<crate::runs::models::SqlRunHost>(claim, stale_claim_timeout)
        .await
}
