//! The host maps invalidations to its topics and reads skipped events from its event log.
use crate::acknowledgements::models::RecordedSkip;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ChangeKey, ControlTransaction};
use uuid::Uuid;

pub trait AcknowledgementHost: dagnet_auth::access::types::AccessAction + Send + Sync {
    fn run_changed(run_id: Uuid) -> ChangeKey;
    fn attention_changed(location_id: Uuid, target: &str) -> ChangeKey;
    fn recorded_skip(
        transaction: ControlTransaction,
        storage_id: i64,
    ) -> impl Future<Output = Result<(ControlTransaction, Option<RecordedSkip>, bool), ControlError>>
    + Send;
}
