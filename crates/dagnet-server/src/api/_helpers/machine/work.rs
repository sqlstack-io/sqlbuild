use crate::api::main::machine::require_location::require_location;
use crate::platform::main::work::record_progress::record_progress;
use crate::platform::models::LocationWorkProgress;
use axum::extract::{Path, State};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::{JsonBody, MutationResponse};
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

#[utoipa::path(post, path = "/api/locations/{location_id}/work/{request_id}/progress",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)), request_body = LocationWorkProgress,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Work claim expired, was replaced or stalled")), security(("bearer" = [])))]
pub(crate) async fn progress<R: crate::platform::types::WorkRecord + Sync + 'static>(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, request_id)): Path<(Uuid, Uuid)>,
    JsonBody(progress): JsonBody<LocationWorkProgress>,
) -> Result<Json<MutationResponse>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(MutationResponse {
        applied: record_progress::<R>(&store, (location_id, request_id), &progress).await?,
    }))
}
