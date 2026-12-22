//! Publish a new pinned execution and its operator audit atomically, including retry identity.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::runs::_helpers::lifecycle::retries::replace_queued_retries;
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::_helpers::requests::publication::publish_request;
use crate::runs::_helpers::requests::rerun::frozen_rerun;
use crate::runs::_helpers::requests::run_id::refuse_derived_run_id;
use crate::runs::constants::RERUN_AUDIT_TAG;
use crate::runs::models::{RerunRequest, RunRequest};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::request_retry::request_retry;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// No credentials means a trusted direct-store owner, never an HTTP-supplied role.
pub(crate) async fn request_rerun_in(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    request: &RerunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let mut context = context.clone();
    let mut prepared = None;
    if let Some(credentials) = credentials {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT request_json FROM sqb_runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        let frozen: RunRequest;
        if let Some(row) = rows.into_iter().next() {
            frozen = serde_json::from_value(row["request_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            (transaction, context) = authorize_execution(
                transaction,
                (&context, credentials),
                (&frozen, Action::RunRerun),
            )
            .await?;
        } else {
            (transaction, (context, frozen)) =
                frozen_rerun(transaction, (&context, Some(credentials)), request).await?;
        }
        prepared = Some(frozen);
    }
    if context.actor.trim().is_empty()
        || context.granting_role.trim().is_empty()
        || request.reason.trim().is_empty()
    {
        return Err(ControlError::Invalid(
            "rerun needs an actor, granting role and reason".into(),
        ));
    }
    let event_id = Uuid::new_v5(&request.run_id, RERUN_AUDIT_TAG);
    let (transaction, retry) =
        request_retry(transaction, &context, (request.run_id, &json!(request))).await?;
    if retry {
        return Ok((transaction, false));
    }
    let (transaction, frozen) = if let Some(frozen) = prepared {
        (transaction, frozen)
    } else {
        let (transaction, (_, frozen)) =
            frozen_rerun(transaction, (&context, None), request).await?;
        (transaction, frozen)
    };
    let (transaction, _) = publish_request(transaction, &frozen).await?;
    let transaction = replace_queued_retries(transaction, &frozen).await?;
    let transaction =
        record_authored(transaction, &context, (request.run_id, &json!(request))).await?;
    let transaction = append_audit(
        transaction,
        &context,
        (event_id, "run.rerun_requested"),
        (
            json!({"location_id": frozen.location_id, "target": frozen.target, "job_key": frozen.job_key, "run_id": request.run_id}),
            json!({"source_run_id": request.source_run_id}),
            json!({"request": request, "frozen": frozen}),
        ),
    ).await?;
    Ok((transaction, true))
}
