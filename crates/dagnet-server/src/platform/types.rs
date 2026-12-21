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
