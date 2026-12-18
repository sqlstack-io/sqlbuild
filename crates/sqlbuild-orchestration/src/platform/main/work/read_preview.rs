//! A person's own preview and, once its location answered, its rows, read with the preview permission.

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::platform::_helpers::location::preview_access::authorize_preview;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{LocationWork, LocationWorkRecord};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

pub async fn read_preview(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<Option<LocationWorkRecord>, ControlError> {
    let (transaction, context) = authorize_preview(
        begin(store, TransactionMode::Read).await?,
        (context, principal),
        (location_id, target),
    )
    .await?;
    let (transaction, record) =
        read_target_work(transaction, (location_id, target, request_id)).await?;
    commit(transaction).await?;
    Ok(record.filter(|record| {
        matches!(record.request_json.work, LocationWork::Preview { .. })
            && record.requested_by == context.actor
    }))
}
