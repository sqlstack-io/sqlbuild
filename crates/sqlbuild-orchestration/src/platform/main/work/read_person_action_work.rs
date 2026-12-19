//! A person's connection test or preview, read with the permission that requested it; a preview's rows only for the person who asked.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::platform::_helpers::location::location_actions::authorize_location_action;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{LocationWork, LocationWorkRecord};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::{begin::begin, commit::commit};
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn read_person_action_work(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    action: Action,
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<Option<LocationWorkRecord>, ControlError> {
    let (transaction, context) = authorize_location_action(
        begin(store, TransactionMode::Read).await?,
        (context, Some(principal)),
        (action, location_id, target),
    )
    .await?;
    let (transaction, record, _) =
        read_target_work(transaction, (location_id, target, request_id)).await?;
    commit(transaction).await?;
    Ok(
        record.filter(|record| match (action, &record.request_json.work) {
            (Action::ConnectionTest, LocationWork::CheckConnection {}) => true,
            (Action::DataPreview, LocationWork::Preview { .. }) => {
                record.requested_by == context.actor
            }
            _ => false,
        }),
    )
}
