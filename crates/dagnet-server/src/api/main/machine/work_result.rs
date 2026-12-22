use crate::api::main::machine::require_location::require_location;
use axum::extract::{Path, State};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub fn work_result<
    T: crate::platform::types::WorkRecord + serde::Serialize + 'static,
    F: Future<Output = Result<Option<T>, ControlError>> + Send + 'static,
>(
    handle: impl Fn(ControlStore, Uuid) -> F + Copy + Send + Sync + 'static,
) -> axum::routing::MethodRouter<ControlStore> {
    axum::routing::get(
        move |State(store): State<ControlStore>,
              Extension(identity): Extension<TokenIdentity>,
              Path((location_id, request_id)): Path<(Uuid, Uuid)>| async move {
            require_location(&identity, location_id)?;
            Ok::<Json<Option<T>>, ApiError>(Json(
                handle(store, request_id)
                    .await?
                    .filter(|record| record.location_id() == location_id),
            ))
        },
    )
}
