use crate::api::models::{LoginMode, ServerSettings};
use crate::api::types::ServerConfiguration;
use crate::health::main::read_installation::read_installation;
use axum::extract::State;
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::access::types::AccessAction;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_store::store::models::ControlStore;
#[utoipa::path(get, path = "/api/admin/server", operation_id = "readServerSettings",
    responses((status = 200, body = ServerSettings), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn server<A: AccessAction + Send + Sync, F: ServerConfiguration>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Extension(facts), Extension(login_mode)): (Extension<F>, Extension<LoginMode>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<ServerSettings>, ApiError> {
    let installation = read_installation::<A>(&store, (&context, principal)).await?;
    Ok(Json(facts.settings(&store, login_mode, installation)))
}
