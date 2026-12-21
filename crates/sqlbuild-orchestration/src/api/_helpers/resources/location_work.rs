//! Locations may poll and complete only their own work; enqueueing stays a trusted-owner action.

use dagnet_server::api::main::machine::require_location::require_location;

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::complete_location_work::complete_location_work;
use crate::platform::main::work::location_work::location_work;
use crate::platform::main::work::report_work_progress::report_work_progress;
use crate::platform::models::{LocationWorkClaim, LocationWorkRecord, LocationWorkResult};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::JsonBody;
use dagnet_api::api::models::MutationResponse;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::main::machine::record_work_refusal::record_work_refusal;
use dagnet_server::api::models::RequestId;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_server::platform::models::LocationWorkProgress;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(post, path = "/api/locations/{location_id}/work/poll",
    params(("location_id" = Uuid, Path)), request_body = LocationWorkPoll,
    responses((status = 200, body = Option<LocationWorkClaim>), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn poll(
    (State(store), Extension(identity)): (State<ControlStore>, Extension<TokenIdentity>),
    Path(location_id): Path<Uuid>,
    (request_id, peer): (
        Option<Extension<RequestId>>,
        Option<Extension<ConnectInfo<SocketAddr>>>,
    ),
    JsonBody(poll): JsonBody<LocationWorkPoll>,
) -> Result<Json<Option<LocationWorkClaim>>, ApiError> {
    require_location(&identity, location_id)?;
    let claim = claim_location_work(&store, location_id, &poll).await;
    if let Err(ControlError::UnregisteredInstance(_)) = &claim {
        let refused = (
            request_id.map_or_else(Uuid::now_v7, |Extension(RequestId(id))| id),
            peer.map(|Extension(ConnectInfo(peer))| peer.ip().to_canonical()),
        );
        drop(record_work_refusal(&store, (location_id, &poll.target), refused).await);
    }
    Ok(Json(claim?))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/work/{request_id}",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)), request_body = LocationWorkResult,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Work claim expired or was replaced")), security(("bearer" = [])))]
pub(crate) async fn complete(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, request_id)): Path<(Uuid, Uuid)>,
    JsonBody(result): JsonBody<LocationWorkResult>,
) -> Result<Json<MutationResponse>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(MutationResponse {
        applied: complete_location_work(&store, (location_id, request_id), &result).await?,
    }))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/work/{request_id}",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses((status = 200, body = Option<LocationWorkRecord>),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn result(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, request_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Option<LocationWorkRecord>>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(location_work(&store, request_id).await?.filter(
        |record| record.request_json.location_id == location_id,
    )))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/work/{request_id}/progress",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)), request_body = LocationWorkProgress,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Work claim expired, was replaced or stalled")), security(("bearer" = [])))]
pub(crate) async fn progress(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, request_id)): Path<(Uuid, Uuid)>,
    JsonBody(progress): JsonBody<LocationWorkProgress>,
) -> Result<Json<MutationResponse>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(MutationResponse {
        applied: report_work_progress(&store, (location_id, request_id), &progress).await?,
    }))
}
