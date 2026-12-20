//! Worker resource reports bind to the authenticated run and claim, never a caller-supplied actor.

use crate::api::models::ServerFacts;
use crate::run_output::main::publish_output_batch::publish_output_batch;
use crate::run_output::models::{OutputBatch, OutputBatchReceipt};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use sqlbuild_recall::records::models::OutputChunk;
use sqlbuild_recall::store::models::InsertOutcome;
use uuid::Uuid;

use crate::run_output::models::OutputPublication;
use crate::run_output::models::RecallBatch;
use crate::runs::constants::MAX_RUN_CHANGE_BATCH;
use crate::runs::main::execution::change_run_batch::change_run_batch;
use crate::runs::main::execution::change_run_linked::change_run_linked;
use crate::runs::main::execution::heartbeat_run::heartbeat_run;
use crate::runs::main::execution::publish_run_output::publish_run_output;
use crate::runs::main::execution::publish_run_recall::publish_run_recall;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::models::{
    RunAuthority, RunChangeBatch, RunChangeBatchReceipt, RunChangeRequest, RunExecution,
};
use crate::worker::models::HeartbeatResponse;
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::JsonBody;
use dagnet_api::api::models::MutationResponse;
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/runs/{run_id}/execution", params(("run_id" = Uuid, Path)),
    responses((status = 200, body = RunExecution), (status = 401, description = "Inactive claim or invalid credential"),
        (status = 403, description = "Run not authorized")), security(("bearer" = [])))]
pub(crate) async fn execution(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path(run_id): Path<Uuid>,
) -> Result<Json<RunExecution>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    let execution = run_execution(&store, (run_id, claim_id), facts.stale_claim_timeout)
        .await?
        .ok_or_else(|| ApiError {
            status: StatusCode::UNAUTHORIZED,
            message: "run claim is no longer active".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?;
    Ok(Json(execution))
}

#[utoipa::path(post, path = "/api/runs/{run_id}/events", operation_id = "report_run_event", params(("run_id" = Uuid, Path)),
    request_body = RunChangeRequest,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn report(
    (State(store), Extension(liveness)): (
        State<ControlStore>,
        Extension<crate::liveness::models::Liveness>,
    ),
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path(run_id): Path<Uuid>,
    JsonBody(request): JsonBody<RunChangeRequest>,
) -> Result<Json<MutationResponse>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    if request.run_id != run_id || request.claim_id != Some(claim_id) {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "report does not match the authenticated run and claim".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    let applied = if matches!(request.change, crate::runs::models::RunChange::Started) {
        liveness
            .started((run_id, claim_id), request.event_id)
            .await?
    } else {
        change_run_linked(
            &store,
            (RunAuthority::Worker { run_id, claim_id }, &request),
            facts.origin.as_deref(),
        )
        .await?
    };
    Ok(Json(MutationResponse { applied }))
}

#[utoipa::path(post, path = "/api/runs/{run_id}/events/batches", operation_id = "report_run_event_batch", params(("run_id" = Uuid, Path)),
    request_body = RunChangeBatch,
    responses((status = 200, body = RunChangeBatchReceipt), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn report_batch(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path(run_id): Path<Uuid>,
    JsonBody(batch): JsonBody<RunChangeBatch>,
) -> Result<Json<RunChangeBatchReceipt>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    if batch.changes.len() > MAX_RUN_CHANGE_BATCH {
        return Err(ApiError {
            status: StatusCode::BAD_REQUEST,
            message: format!(
                "a batch holds at most {MAX_RUN_CHANGE_BATCH} changes, not {}",
                batch.changes.len()
            ),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    if batch
        .changes
        .iter()
        .any(|request| request.run_id != run_id || request.claim_id != Some(claim_id))
    {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "report does not match the authenticated run and claim".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    let applied = change_run_batch(
        &store,
        (RunAuthority::Worker { run_id, claim_id }, &batch.changes),
        facts.origin.as_deref(),
    )
    .await?;
    Ok(Json(RunChangeBatchReceipt { applied }))
}

#[utoipa::path(post, path = "/api/runs/{run_id}/heartbeat", params(("run_id" = Uuid, Path)),
    responses((status = 200, body = HeartbeatResponse), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Run not authorized")), security(("bearer" = [])))]
pub(crate) async fn heartbeat(
    Extension(store): Extension<crate::liveness::models::Liveness>,
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path(run_id): Path<Uuid>,
) -> Result<Json<HeartbeatResponse>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    Ok(Json(
        heartbeat_run(store, (run_id, claim_id), facts.stale_claim_timeout).await?,
    ))
}

#[utoipa::path(post, path = "/api/runs/{run_id}/output", params(("run_id" = Uuid, Path)),
    request_body = Vec<OutputChunk>,
    responses((status = 200, body = OutputPublication), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn output(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path(run_id): Path<Uuid>,
    JsonBody(chunks): JsonBody<Vec<OutputChunk>>,
) -> Result<Json<OutputPublication>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    Ok(Json(
        publish_run_output(&store, (run_id, claim_id), &chunks).await?,
    ))
}

#[utoipa::path(post, path = "/api/runs/{run_id}/output/batches", params(("run_id" = Uuid, Path)),
    request_body = OutputBatch,
    responses((status = 200, body = OutputBatchReceipt), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("bearer" = [])))]
pub(crate) async fn output_batch(
    (State(store), Extension(facts)): (State<ControlStore>, Extension<ServerFacts>),
    Extension(identity): Extension<TokenIdentity>,
    Path(run_id): Path<Uuid>,
    JsonBody(batch): JsonBody<OutputBatch>,
) -> Result<Json<OutputBatchReceipt>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    let output = facts.output.ok_or_else(no_output_store)?;
    Ok(Json(
        publish_output_batch(&store, &output, (run_id, claim_id), batch).await?,
    ))
}

/// A server started without an output store refuses output, saying why.
pub(crate) fn no_output_store() -> ApiError {
    ApiError {
        status: StatusCode::SERVICE_UNAVAILABLE,
        message: "this server keeps no run output store".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}

#[utoipa::path(post, path = "/api/runs/{run_id}/recall", params(("run_id" = Uuid, Path)),
    request_body = RecallBatch,
    responses((status = 200, body = InsertOutcome), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn recall(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path(run_id): Path<Uuid>,
    JsonBody(batch): JsonBody<RecallBatch>,
) -> Result<Json<InsertOutcome>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    Ok(Json(
        publish_run_recall(&store, (run_id, claim_id), &batch).await?,
    ))
}

fn require_worker(identity: &TokenIdentity, run_id: Uuid) -> Result<Uuid, ApiError> {
    if let CredentialScope::Run {
        run_id: permitted,
        claim_id,
    } = identity.scope
        && permitted == run_id
    {
        return Ok(claim_id);
    }
    Err(ApiError {
        status: StatusCode::FORBIDDEN,
        message: "credential does not authorize this run".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    })
}
