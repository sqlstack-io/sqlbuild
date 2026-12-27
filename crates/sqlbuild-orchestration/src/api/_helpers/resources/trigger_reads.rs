//! Trigger definitions are visible only within the authenticated location.

use dagnet_server::api::main::machine::require_location::require_location;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::declarations::models::TriggerRecord;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/triggers", operation_id = "list_triggers",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Vec<TriggerRecord>), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized")), security(("bearer" = [])))]
pub(crate) async fn current(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
) -> Result<Json<Vec<TriggerRecord>>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        list_triggers::<TriggerRecord>(&store, location_id, &target).await?,
    ))
}
