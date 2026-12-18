//! A person asks a location to preview one model's rows, with the preview permission on that location and target, because the preview spends warehouse time.

use chrono::Duration;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::platform::_helpers::location::liveness::require_checking_in;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::main::work::enqueue_location_work::enqueue_location_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{
    LocationWork, LocationWorkRecord, LocationWorkRequest, PersonPreviewRequest,
};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// The most rows one preview reads.
const MAX_PREVIEW_ROWS: u32 = 1_000;

/// Queue a preview of `request.model` on `target`; `false` when this request ID was already queued by the same caller.
pub async fn request_preview(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    request: &PersonPreviewRequest,
) -> Result<bool, ControlError> {
    if target.trim().is_empty() || request.model.trim().is_empty() {
        return Err(ControlError::Invalid(
            "a preview needs a target and a model".into(),
        ));
    }
    if !(1..=MAX_PREVIEW_ROWS).contains(&request.limit) {
        return Err(ControlError::Invalid(format!(
            "a preview reads from 1 to {MAX_PREVIEW_ROWS} rows"
        )));
    }
    let (transaction, context) = authorize_preview(
        begin(store, TransactionMode::Write).await?,
        (context, principal),
        (location_id, target),
    )
    .await?;
    let work = LocationWorkRequest {
        request_id: request.request_id,
        location_id,
        target: target.to_owned(),
        reason: format!("preview {}", request.model),
        work: LocationWork::Preview {
            model: request.model.clone(),
            limit: request.limit,
            defer_to: request.defer_to.clone().filter(|name| !name.trim().is_empty()),
        },
    };
    let (transaction, previous) = read_location_work(transaction, request.request_id).await?;
    if let Some(previous) = previous {
        if previous.record.request_json != work || previous.record.requested_by != context.actor {
            return Err(ControlError::Invalid(
                "location work ID already has different content or actor".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction = require_checking_in(transaction, (location_id, target), "preview").await?;
    commit(enqueue_location_work(transaction, &context, &work, Duration::minutes(5)).await?)
        .await?;
    Ok(true)
}

/// A preview's request and, once the location answered, its document.
pub async fn read_preview(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<Option<LocationWorkRecord>, ControlError> {
    let (transaction, _) = authorize_preview(
        begin(store, TransactionMode::Read).await?,
        (context, principal),
        (location_id, target),
    )
    .await?;
    let (transaction, record) =
        read_target_work(transaction, (location_id, target, request_id)).await?;
    commit(transaction).await?;
    Ok(record.filter(|record| matches!(record.request_json.work, LocationWork::Preview { .. })))
}

async fn authorize_preview(
    transaction: ControlTransaction,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    authorize_person(
        transaction,
        (context, principal),
        &PermissionScope::action(Action::DataPreview, Some((location_id, target))),
        DefaultRole::None,
    )
    .await
}
