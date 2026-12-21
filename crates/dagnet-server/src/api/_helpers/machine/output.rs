use crate::api::main::machine::_no_output_store::no_output_store;
use crate::api::main::machine::require_worker::require_worker;
use crate::run_output::main::publish_output_batch::publish_output_batch;
use crate::run_output::models::OutputStore;
use crate::run_output::models::{OutputBatch, OutputBatchReceipt};
use axum::extract::{Path, State};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::JsonBody;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
#[utoipa::path(post, path = "/api/runs/{run_id}/output/batches", params(("run_id" = Uuid, Path)),
    request_body = OutputBatch,
    responses((status = 200, body = OutputBatchReceipt), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Run not authorized"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("bearer" = [])))]
pub(crate) async fn output_batch<P: crate::run_output::types::OutputProgress>(
    (State(store), Extension(output)): (State<ControlStore>, Extension<Option<OutputStore>>),
    Extension(identity): Extension<TokenIdentity>,
    Path(run_id): Path<Uuid>,
    JsonBody(batch): JsonBody<OutputBatch>,
) -> Result<Json<OutputBatchReceipt>, ApiError> {
    let claim_id = require_worker(&identity, run_id)?;
    let output = output.ok_or_else(no_output_store)?;
    Ok(Json(
        publish_output_batch::<P>(&store, &output, (run_id, claim_id), batch).await?,
    ))
}
