//! Anyone who can see a target's runs marks a condition handled as it looks now, as an audit event.

use serde_json::json;
use uuid::Uuid;

use crate::access::main::authorize_listing::authorize_listing;
use crate::acknowledgements::_helpers::attention_state::{prior_attention, unchanged};
use crate::acknowledgements::constants::{
    ACKNOWLEDGED, MAX_KEY_CHARS, MAX_REASON_CHARS, MAX_SHAPE_BYTES, WITHDRAWN,
};
use crate::acknowledgements::models::PriorAttention;
use crate::acknowledgements::models::{AttentionAcknowledgementRequest, AttentionSnooze};
use crate::api::models::DefaultRole;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

fn validate(request: &AttentionAcknowledgementRequest) -> Result<(), ControlError> {
    let key = request.key.as_str();
    if key.trim().is_empty()
        || key.chars().count() > MAX_KEY_CHARS
        || key.chars().any(char::is_control)
    {
        return Err(ControlError::Invalid(format!(
            "attention key must be 1 to {MAX_KEY_CHARS} characters without control characters"
        )));
    }
    if !request.shape.is_object() {
        return Err(ControlError::Invalid(
            "attention shape must be a JSON object".into(),
        ));
    }
    if request.shape.to_string().len() > MAX_SHAPE_BYTES {
        return Err(ControlError::Invalid(format!(
            "attention shape must be at most {MAX_SHAPE_BYTES} bytes"
        )));
    }
    if request.acknowledged && request.withdraws.is_some() {
        return Err(ControlError::Invalid(
            "only a withdrawal can name the acknowledgement it withdraws".into(),
        ));
    }
    if request
        .reason
        .as_ref()
        .is_some_and(|reason| reason.trim().is_empty() || reason.chars().count() > MAX_REASON_CHARS)
    {
        return Err(ControlError::Invalid(format!(
            "attention reason must be 1 to {MAX_REASON_CHARS} characters"
        )));
    }
    Ok(())
}

/// Whether the acknowledgement changed; the same shape again applies only once the last one lapsed.
pub async fn acknowledge_person_attention<A: crate::acknowledgements::types::AcknowledgementHost>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, request): (Uuid, &str, &AttentionAcknowledgementRequest),
    (default_role, snooze): (DefaultRole, AttentionSnooze),
) -> Result<bool, ControlError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let (transaction, context) = authorize_listing::<A>(
        begin(store, TransactionMode::Write).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    validate(request)?;
    let body =
        serde_json::to_value(request).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, prior) =
        prior_attention(transaction, (location_id, target), (request, &body)).await?;
    let PriorAttention::Standing(standing) = prior else {
        commit(transaction).await?;
        return Ok(false);
    };
    if unchanged(&standing, request, (transaction.now, snooze)) {
        commit(transaction).await?;
        return Ok(false);
    }
    let action = if request.acknowledged {
        ACKNOWLEDGED
    } else {
        WITHDRAWN
    };
    let mut transaction = append_audit(
        transaction,
        &context,
        (request.event_id, action),
        (
            json!({"location_id": location_id, "target": target, "key": request.key, "shape": request.shape, "reason": request.reason, "request": body}),
            json!({"acknowledged": standing.acknowledged, "shape": standing.shape}),
            json!({"acknowledged": request.acknowledged, "shape": request.shape}),
        ),
    )
    .await?;
    transaction
        .changes
        .insert(A::attention_changed(location_id, target));
    commit(transaction).await?;
    Ok(true)
}
