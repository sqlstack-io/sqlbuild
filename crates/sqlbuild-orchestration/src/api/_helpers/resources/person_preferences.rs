//! The signed-in person sets their own preferences; the bootstrap reads them back.

use axum::extract::{Path, State};
use axum::{Extension, Json};

use crate::api::models::MutationResponse;
use crate::preferences::main::set_person_preference::set_person_preference;
use crate::preferences::models::PreferenceUpdate;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(put, path = "/api/control/preferences/{key}", operation_id = "setPreference",
    params(("key" = String, Path), ("x-sqb-csrf" = String, Header)), request_body = PreferenceUpdate,
    responses((status = 200, body = MutationResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody, description = "Not a known preference"),
        (status = 401, description = "Session rejected")), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn set(
    State(store): State<ControlStore>,
    Path(key): Path<String>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(update): Json<PreferenceUpdate>,
) -> Result<Json<MutationResponse>, ApiError> {
    set_person_preference(&store, principal, (&key, &update)).await?;
    Ok(Json(MutationResponse { applied: true }))
}
