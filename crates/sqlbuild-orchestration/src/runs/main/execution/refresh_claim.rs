//! Heartbeats update only liveness; recovery is a durable transition in that same transaction.

use uuid::Uuid;

use crate::run_core::lost_runs::models::StaleClaimTimeout;
use crate::run_core::runs::models::HeartbeatResponse;
use crate::runs::models::SqlRunHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Refresh the authenticated worker's claim and return pending cancellation and node waits.
pub(crate) async fn refresh_claim(
    stores: (&ControlStore, &ControlStore),
    claim: (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<HeartbeatResponse, ControlError> {
    crate::run_core::runs::main::execution::refresh_claim::refresh_claim::<SqlRunHost>(
        stores,
        claim,
        stale_claim_timeout,
    )
    .await
}
