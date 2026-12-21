//! Only report access for display. Every request still checks its own authorization.
use crate::api::models::{ControlBootstrap, LoginMode, ProxyLogoutUrl, ProxyProfile};
use axum::http::StatusCode;
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_control::preferences::main::read_person_preferences::read_person_preferences;
use dagnet_store::store::models::ControlStore;

use crate::api::models::DefaultRole;
use axum::extract::State;
use dagnet_auth::credentials::models::AuthenticatedPerson;
#[utoipa::path(get, path = "/api/control/bootstrap", operation_id = "readBootstrap", tag = "person_bootstrap",
    responses((status = 200, body = ref("#/components/schemas/ControlBootstrap"), content_type = "application/json"), (status = 401, description = "Session rejected or person disabled")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn bootstrap<F: crate::api::types::ServerConfiguration>(
    State(store): State<ControlStore>,
    (Extension(default_role), Extension(login_mode), Extension(facts)): (
        Extension<DefaultRole>,
        Extension<LoginMode>,
        Extension<F>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    (profile, logout_url): (
        Option<Extension<ProxyProfile>>,
        Option<Extension<ProxyLogoutUrl>>,
    ),
) -> Result<Json<ControlBootstrap<F::PersonAccess>>, ApiError> {
    let (version, access) = facts.bootstrap(&store, principal, default_role).await?;
    let Some(access) = access else {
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
        version,
        login_mode,
        access,
        display_name: profile.display_name,
        email: profile.email,
        logout_url: logout_url.map(|Extension(ProxyLogoutUrl(url))| url),
        preferences: read_person_preferences(&store, principal).await?,
    }))
}
