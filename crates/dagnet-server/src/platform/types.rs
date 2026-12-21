use dagnet_store::store::{
    errors::ControlError,
    models::{ChangeKey, ControlTransaction},
};
use uuid::Uuid;

/// A host parses its own observations and closes work that missed its last progress deadline.
pub trait HeartbeatReport: serde::Serialize + serde::de::DeserializeOwned + Eq + Sync {
    fn target(&self) -> &str;
    fn session_id(&self) -> Uuid;
    fn event_id(&self) -> Uuid;
    fn topic() -> impl serde::Serialize + Send;
    fn change(&self, location_id: Uuid) -> ChangeKey;
    fn fence_overdue(
        &self,
        transaction: ControlTransaction,
        location_id: Uuid,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
}
/// A change feed's unread bytes, and the event and data of the frame under way.
pub type FeedRead = (Vec<u8>, Vec<u8>, Vec<u8>);

/// The host sets a lease length for each kind and records its terminal outcome on a stall.
pub trait WorkRecord: serde::de::DeserializeOwned + Send {
    const KINDS: &'static [&'static str];
    fn expires_at(&self) -> chrono::DateTime<chrono::Utc>;
    fn lease_seconds(&self) -> i64;
    fn location_id(&self) -> Uuid;
    fn progress_target(&self) -> Result<&str, ControlError>;
    fn completed_claim(&self) -> Option<Uuid>;
    fn close_stalled(
        transaction: ControlTransaction,
        stored: &crate::platform::models::StoredLocationWork<Self>,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    fn fail_stalled(
        transaction: ControlTransaction,
        scope: (Uuid, &str),
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
}
