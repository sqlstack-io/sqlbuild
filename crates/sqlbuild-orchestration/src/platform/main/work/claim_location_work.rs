use crate::platform::models::{LocationWorkClaim, LocationWorkRecord};
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub async fn claim_location_work(
    store: &ControlStore,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let claim = dagnet_server::platform::main::work::claim_location_work::claim_location_work::<
        LocationWorkRecord,
    >(store, location_id, poll)
    .await?;
    Ok(
        claim.map(|(record, claim_id, lease_expires_at)| LocationWorkClaim {
            request: record.request_json,
            generation: record.generation,
            claim_id,
            session_id: poll.session_id,
            lease_expires_at,
        }),
    )
}
