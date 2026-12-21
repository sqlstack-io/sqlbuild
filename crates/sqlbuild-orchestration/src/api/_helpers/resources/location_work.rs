//! Bind the host's work payloads to the shared location endpoints and their OpenAPI signatures.
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::complete_location_work::complete_location_work;
use crate::platform::main::work::location_work::location_work;
use crate::platform::models::{LocationWorkClaim, LocationWorkRecord, LocationWorkResult};
use axum::routing::MethodRouter;
use dagnet_api::api::models::MutationResponse;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::models::ControlStore;
#[utoipa::path(post, path = "/api/locations/{location_id}/work/poll",
    params(("location_id" = Uuid, Path)), request_body = LocationWorkPoll,
    responses((status = 200, body = Option<LocationWorkClaim>), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized")),
    security(("bearer" = [])))]
pub(crate) fn poll() -> MethodRouter<ControlStore> {
    dagnet_server::api::main::machine::work_poll::work_poll(|store, id, poll| async move {
        claim_location_work(&store, id, &poll).await
    })
}
#[utoipa::path(post, path = "/api/locations/{location_id}/work/{request_id}",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)), request_body = LocationWorkResult,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Work claim expired or was replaced")), security(("bearer" = [])))]
pub(crate) fn complete() -> MethodRouter<ControlStore> {
    dagnet_server::api::main::machine::work_complete::work_complete(
        |store, scope, result| async move { complete_location_work(&store, scope, &result).await },
    )
}
#[utoipa::path(get, path = "/api/locations/{location_id}/work/{request_id}",
    params(("location_id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses((status = 200, body = Option<LocationWorkRecord>),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized")),
    security(("bearer" = [])))]
pub(crate) fn result() -> MethodRouter<ControlStore> {
    dagnet_server::api::main::machine::work_result::work_result(|store, id| async move {
        location_work(&store, id).await
    })
}
