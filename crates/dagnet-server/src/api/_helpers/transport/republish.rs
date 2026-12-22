//! Republish callers use the same principal to queue the request and read the result.
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::RepublishWaitQuery;
use crate::platform::models::{PersonWorkRequest, RepublishStatus};

use crate::api::models::Republisher;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/republish",
    operation_id = "requestRepublish",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("x-csrf" = String, Header),
        ("wait" = Option<u64>, Query, description = "Seconds to wait for the new snapshot or the publish error, at most 60; 0 or absent returns at once")),
    request_body = PersonWorkRequest,
    responses((status = 200, body = RepublishStatus), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 409, description = "The location isn't checking in", body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn request<H: crate::api::types::RepublishHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target)), Query(options)): (
        Path<(Uuid, String)>,
        Query<RepublishWaitQuery>,
    ),
    Republisher(principal): Republisher,
    Json(request): Json<PersonWorkRequest>,
) -> Result<Json<RepublishStatus>, ApiError> {
    H::request_republish(
        &store,
        (&context, principal),
        (location_id, &target),
        &request,
    )
    .await?;
    let status = H::read_republish(
        &store,
        (&context, principal),
        (location_id, &target, request.request_id),
        options.wait.unwrap_or_default(),
    )
    .await?
    .ok_or_else(|| ControlError::Invalid("the republish request disappeared".into()))?;
    Ok(Json(status))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/republish/{request_id}",
    operation_id = "readRepublish",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path),
        ("wait" = Option<u64>, Query, description = "Seconds to wait while the republish is pending, at most 60")),
    responses((status = 200, body = Option<RepublishStatus>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read<H: crate::api::types::RepublishHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target, request_id)), Query(options)): (
        Path<(Uuid, String, Uuid)>,
        Query<RepublishWaitQuery>,
    ),
    Republisher(principal): Republisher,
) -> Result<Json<Option<RepublishStatus>>, ApiError> {
    Ok(Json(
        H::read_republish(
            &store,
            (&context, principal),
            (location_id, &target, request_id),
            options.wait.unwrap_or_default(),
        )
        .await?,
    ))
}
