//! The host supplies its event payload types and maps invalidations to its topics.
use dagnet_store::store::models::ChangeKey;
use uuid::Uuid;
pub trait AcknowledgementHost: dagnet_auth::access::types::AccessAction + Send + Sync {
    fn run_changed(run_id: Uuid) -> ChangeKey;
    fn attention_changed(location_id: Uuid, target: &str) -> ChangeKey;
    type LocationState: serde::de::DeserializeOwned + Send;
    type RunFailure: serde::de::DeserializeOwned + Send;
}
