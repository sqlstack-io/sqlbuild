use crate::api::main::machine::require_location::require_location;
use axum::extract::{Path, State};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::{JsonBody, MutationResponse};
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub fn work_complete<
    T: serde::de::DeserializeOwned + Send + 'static,
    F: Future<Output = Result<bool, ControlError>> + Send + 'static,
>(
    handle: impl Fn(ControlStore, (Uuid, Uuid), T) -> F + Copy + Send + Sync + 'static,
) -> axum::routing::MethodRouter<ControlStore> {
    axum::routing::post(
        move |State(store): State<ControlStore>,
              Extension(identity): Extension<TokenIdentity>,
              Path((location_id, request_id)): Path<(Uuid, Uuid)>,
              JsonBody(result): JsonBody<T>| async move {
            require_location(&identity, location_id)?;
            Ok::<Json<MutationResponse>, ApiError>(Json(MutationResponse {
                applied: handle(store, (location_id, request_id), result).await?,
            }))
        },
    )
}
