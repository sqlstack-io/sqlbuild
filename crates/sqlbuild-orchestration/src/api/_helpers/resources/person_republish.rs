//! A person, a script with their session, or anyone where the server opens anonymous republish, asks a location to publish again and reads back its sets.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::platform::main::work::read_republish::read_republish;
use crate::platform::main::work::request_republish::request_republish;
use dagnet_server::discovered_sets::main::read_person_discovered::read_person_discovered;
use dagnet_server::discovered_sets::models::DiscoveredReadback;
use dagnet_server::platform::models::{PersonWorkRequest, RepublishStatus};

use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::api::models::Republisher;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/discovered",
    operation_id = "readDiscovered",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Option<DiscoveredReadback>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn discovered(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Republisher(principal): Republisher,
) -> Result<Json<Option<DiscoveredReadback>>, ApiError> {
    Ok(Json(
        read_person_discovered::<Action>(
            &store,
            (&context, principal),
            (location_id, &target),
            default_role,
        )
        .await?,
    ))
}

impl dagnet_server::api::types::RepublishHost for crate::platform::models::LocationWorkRecord {
    async fn request_republish(
        store: &ControlStore,
        caller: (&AuditContext, Option<Uuid>),
        scope: (Uuid, &str),
        request: &PersonWorkRequest,
    ) -> Result<bool, dagnet_store::store::errors::ControlError> {
        request_republish(store, caller, scope, request).await
    }
    async fn read_republish(
        store: &ControlStore,
        caller: (&AuditContext, Option<Uuid>),
        scope: (Uuid, &str, Uuid),
        wait: u64,
    ) -> Result<Option<RepublishStatus>, dagnet_store::store::errors::ControlError> {
        read_republish(store, caller, scope, wait).await
    }
}
