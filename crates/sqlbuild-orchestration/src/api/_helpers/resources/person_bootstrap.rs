//! The UI's first read; it reports access for display and never stands in for a request's authorization.

use axum::http::StatusCode;
use axum::{Extension, Json, extract::State};

use crate::api::models::{ControlBootstrap, ServerFacts};
use crate::authorization::main::people::read_person_access::read_person_access;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_control::preferences::main::read_person_preferences::read_person_preferences;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::api::models::LoginMode;
use dagnet_server::api::models::ProxyLogoutUrl;
use dagnet_server::api::models::ProxyProfile;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/bootstrap", operation_id = "readBootstrap",
    responses((status = 200, body = ControlBootstrap), (status = 401, description = "Session rejected or person disabled")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read(
    State(store): State<ControlStore>,
    (Extension(default_role), Extension(login_mode), Extension(facts)): (
        Extension<DefaultRole>,
        Extension<LoginMode>,
        Extension<ServerFacts>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    (profile, logout_url): (
        Option<Extension<ProxyProfile>>,
        Option<Extension<ProxyLogoutUrl>>,
    ),
) -> Result<Json<ControlBootstrap>, ApiError> {
    let Some(access) = read_person_access(&store, principal, default_role).await? else {
        return Err(ApiError {
            status: StatusCode::UNAUTHORIZED,
            message: "authenticated active person required".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    };
    let profile = profile
        .map(|Extension(profile)| profile)
        .unwrap_or_default();
    Ok(Json(ControlBootstrap {
        version: facts.version,
        login_mode,
        access,
        display_name: profile.display_name,
        email: profile.email,
        logout_url: logout_url.map(|Extension(ProxyLogoutUrl(url))| url),
        preferences: read_person_preferences(&store, principal).await?,
    }))
}
