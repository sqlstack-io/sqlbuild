//! The sidebar's counts read uses live person grants over the whole target, as the listings it stands for do.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::node_states::main::read_person_nav_counts::read_person_nav_counts;
use crate::node_states::models::NavCounts;
use crate::node_states::types::NodeStateCache;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/nav-counts", operation_id = "readPersonNavCounts",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = NavCounts, description = "The target's counts the sidebar shows, each as its listing would count it"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read(
    (State(store), Extension(cache)): (State<ControlStore>, Extension<NodeStateCache>),
    (Extension(context), Extension(default_role)): (
        Extension<AuditContext>,
        Extension<DefaultRole>,
    ),
    Path((location_id, target)): Path<(Uuid, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<NavCounts>, ApiError> {
    Ok(Json(
        read_person_nav_counts(
            (&store, &cache),
            (&context, principal),
            (location_id, &target),
            default_role,
        )
        .await?,
    ))
}
