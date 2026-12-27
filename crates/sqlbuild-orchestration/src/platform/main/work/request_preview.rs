//! A person asks a location to preview one model's rows, with the preview permission on that location and target.

use crate::platform::types::StoredLocationWork;
use chrono::Duration;
use uuid::Uuid;

use crate::api::models::PersonPreviewRequest;
use crate::platform::_helpers::location::preview_access::{
    authorize_preview_targets, checked_defer_to, require_preview_room,
};
use crate::platform::main::work::enqueue_location_work::enqueue_location_work;
use crate::platform::models::{LocationWork, LocationWorkRequest};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::platform::main::maintenance::require_checking_in::require_checking_in;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// Queue a preview of `request.model` on `target`; `false` when this request ID was already queued by the same caller.
pub async fn request_preview(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    request: &PersonPreviewRequest,
) -> Result<bool, ControlError> {
    let defer_to: Option<&str> = checked_defer_to(target, request)?;
    let (transaction, context) =
        authorize_preview_targets((context, principal), (location_id, target, defer_to), store)
            .await?;
    let work = LocationWorkRequest {
        request_id: request.request_id,
        location_id,
        target: target.to_owned(),
        reason: format!("preview {}", request.model),
        work: LocationWork::Preview {
            model: request.model.clone(),
            limit: request.limit,
            defer_to: defer_to.map(str::to_owned),
        },
    };
    let (transaction, previous) =
        read_location_work::<StoredLocationWork>(transaction, request.request_id).await?;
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
    let transaction = require_preview_room(transaction, (location_id, target)).await?;
    commit(enqueue_location_work(transaction, &context, &work, Duration::minutes(5)).await?)
        .await?;
    Ok(true)
}
