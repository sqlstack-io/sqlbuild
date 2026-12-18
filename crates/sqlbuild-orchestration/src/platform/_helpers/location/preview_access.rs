//! Previews spend warehouse time, so requesting and reading one needs the preview permission on its location and target.

use uuid::Uuid;

use crate::api::models::PersonPreviewRequest;
use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::platform::constants::{MAX_PREVIEW_ROWS, PLAN_QUEUE_LIMIT};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

pub(crate) async fn authorize_preview(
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

/// The target to defer unbuilt upstreams to, once the request names a target and model and a limit in range.
pub(crate) fn checked_defer_to<'a>(
    target: &str,
    request: &'a PersonPreviewRequest,
) -> Result<Option<&'a str>, ControlError> {
    let defer_to: Option<&str> = request
        .defer_to
        .as_deref()
        .filter(|name| !name.trim().is_empty());
    let names = [Some(target), Some(request.model.as_str()), defer_to];
    if target.trim().is_empty()
        || request.model.trim().is_empty()
        || names
            .into_iter()
            .flatten()
            .any(|name| name.starts_with('-'))
    {
        return Err(ControlError::Invalid(
            "a preview needs a target and a model, and no name may start with '-'".into(),
        ));
    }
    if !(1..=MAX_PREVIEW_ROWS).contains(&request.limit) {
        return Err(ControlError::Invalid(format!(
            "a preview reads from 1 to {MAX_PREVIEW_ROWS} rows"
        )));
    }
    Ok(defer_to)
}

/// Authorize the preview on `target`, and on the target it defers to when it names one.
pub(crate) async fn authorize_preview_targets(
    (context, principal): (&AuditContext, Uuid),
    (location_id, target, defer_to): (Uuid, &str, Option<&str>),
    store: &ControlStore,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let (transaction, context) = authorize_preview(
        begin(store, TransactionMode::Write).await?,
        (context, principal),
        (location_id, target),
    )
    .await?;
    let transaction = match defer_to {
        Some(other) => {
            authorize_preview(transaction, (&context, principal), (location_id, other))
                .await?
                .0
        }
        None => transaction,
    };
    Ok((transaction, context))
}

/// Refuse a new preview while `PLAN_QUEUE_LIMIT` previews already wait for this target.
pub(crate) async fn require_preview_room(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
        "SELECT COUNT(*) AS queued FROM sqb_location_work w WHERE w.location_id=$1 AND w.target=$2 \
         AND w.completed_at IS NULL AND w.expires_at>$3 AND w.request_json->'work'->>'kind'='preview'",
        vec![Parameter::Id(location_id), Parameter::Text(target.to_owned()), Parameter::Time(now)]).await?;
    if rows
        .first()
        .and_then(|row| row["queued"].as_i64())
        .unwrap_or(0)
        >= PLAN_QUEUE_LIMIT
    {
        return Err(ControlError::Invalid(format!(
            "{PLAN_QUEUE_LIMIT} previews are already waiting for this target; try again shortly"
        )));
    }
    Ok(transaction)
}
