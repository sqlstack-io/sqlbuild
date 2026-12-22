//! Publish a new pinned execution and its operator audit atomically, including retry identity.

use serde_json::json;
use uuid::Uuid;

use crate::runs::main::history::record_authored::record_authored;
use crate::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use crate::runs::main::history::request_retry::request_retry;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

use crate::runs::constants::RERUN_AUDIT_TAG;
use crate::runs::models::RerunRequest;
/// No credentials means a trusted direct-store owner, never an HTTP-supplied role.
pub async fn request_rerun<R: crate::runs::types::RerunExecution>(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    request: &RerunRequest,
    (authorize_execution, frozen_rerun, publish): (
        impl AsyncFnOnce(
            ControlTransaction,
            (&AuditContext, Uuid),
            &R,
        ) -> Result<(ControlTransaction, AuditContext), ControlError>,
        impl AsyncFn(
            ControlTransaction,
            (&AuditContext, Option<Uuid>),
            &RerunRequest,
        ) -> Result<(ControlTransaction, (AuditContext, R)), ControlError>,
        impl AsyncFnOnce(ControlTransaction, &R) -> Result<ControlTransaction, ControlError>,
    ),
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let mut context = context.clone();
    let mut prepared = None;
    if let Some(credentials) = credentials {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        let frozen: R;
        if let Some(row) = rows.into_iter().next() {
            frozen = serde_json::from_value(row["request_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            (transaction, context) =
                authorize_execution(transaction, (&context, credentials), &frozen).await?;
        } else {
            (transaction, (context, frozen)) =
                frozen_rerun(transaction, (&context, Some(credentials)), request).await?;
        }
        prepared = Some(frozen);
    }
    validate_reason(&context, request)?;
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
    let transaction = publish(transaction, &frozen).await?;
    let fields = frozen.admission();
    let transaction =
        record_authored(transaction, &context, (request.run_id, &json!(request))).await?;
    let transaction = append_audit(
        transaction,
        &context,
        (event_id, "run.rerun_requested"),
        (
            json!({"location_id": fields.location_id, "target": fields.target, "job_key": frozen.job_key(), "run_id": request.run_id}),
            json!({"source_run_id": request.source_run_id}),
            json!({"request": request, "frozen": frozen}),
        ),
    ).await?;
    Ok((transaction, true))
}
fn validate_reason(context: &AuditContext, request: &RerunRequest) -> Result<(), ControlError> {
    if context.actor.trim().is_empty()
        || context.granting_role.trim().is_empty()
        || request.reason.trim().is_empty()
    {
        return Err(ControlError::Invalid(
            "rerun needs an actor, granting role and reason".into(),
        ));
    }
    Ok(())
}
