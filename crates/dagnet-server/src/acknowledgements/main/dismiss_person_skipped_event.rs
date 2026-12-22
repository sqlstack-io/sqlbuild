//! Anyone who can see a target's runs dismisses the problem of a stored event skipped as unreadable, for good, as an audit event; the skip stays in the history.

use serde_json::json;
use uuid::Uuid;

use crate::access::main::authorize_listing::authorize_listing;
use crate::acknowledgements::constants::SKIP_DISMISSED;
use crate::acknowledgements::models::{SkippedEvent, SkippedEventDismissalRequest};
use crate::api::models::DefaultRole;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Whether the dismissal changed anything: a skip of this target, or a server-wide one, is dismissed once; a retry or a second dismissal applies nothing.
pub async fn dismiss_person_skipped_event<A: crate::acknowledgements::types::AcknowledgementHost>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, request): (Uuid, &str, &SkippedEventDismissalRequest),
    default_role: DefaultRole,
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
    let body =
        serde_json::to_value(request).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, retried) = query(
        transaction,
        "SELECT scope_json FROM {prefix}security_audit WHERE event_id=$1",
        vec![Parameter::Id(request.event_id)],
    )
    .await?;
    if let Some(previous) = retried.first() {
        if previous["scope_json"].get("request") != Some(&body) {
            return Err(ControlError::Invalid(
                "dismissal event ID already has different content".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let (transaction, recorded) =
        crate::acknowledgements::_helpers::skips::skips_with_dismissals::<A>(transaction).await?;
    let (skip, dismissed) = find_skip(recorded, request.storage_id, (location_id, target))?;
    if dismissed {
        commit(transaction).await?;
        return Ok(false);
    }
    let mut transaction = append_audit(
        transaction,
        &context,
        (request.event_id, SKIP_DISMISSED),
        (
            json!({"location_id": location_id, "target": target, "storage_id": request.storage_id,
                "skipped_event_id": skip.event_id, "event_type": skip.event_type, "request": body}),
            json!({"dismissed": false}),
            json!({"dismissed": true}),
        ),
    )
    .await?;
    transaction
        .changes
        .insert(A::attention_changed(location_id, target));
    commit(transaction).await?;
    Ok(true)
}

/// A dismissal must name a recorded skip of this target or a server-wide event.
fn find_skip(
    recorded: Vec<(SkippedEvent, bool)>,
    storage_id: i64,
    (location_id, target): (Uuid, &str),
) -> Result<(SkippedEvent, bool), ControlError> {
    let skip = recorded
        .into_iter()
        .find(|(event, _)| event.storage_id == storage_id);
    let Some((skip, dismissed)) = skip else {
        return Err(ControlError::Invalid(format!(
            "no skipped stored event with storage ID {}",
            storage_id
        )));
    };
    if skip
        .location_id
        .zip(skip.target.as_deref())
        .is_some_and(|scope| scope != (location_id, target))
    {
        return Err(ControlError::Invalid(
            "the skipped stored event belongs to another location target".into(),
        ));
    }
    Ok((skip, dismissed))
}
