//! Only report access for display. Every request still checks its own authorization.
use crate::api::models::{ControlBootstrap, LoginMode, ProxyLogoutUrl, ProxyProfile};
use axum::http::StatusCode;
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_control::preferences::main::read_person_preferences::read_person_preferences;
use dagnet_store::store::models::ControlStore;

pub async fn bootstrap<T>(
    (store, principal): (&ControlStore, uuid::Uuid),
    (version, login_mode): (String, LoginMode),
    (profile, logout_url): (
        Option<Extension<ProxyProfile>>,
        Option<Extension<ProxyLogoutUrl>>,
    ),
    access: Option<T>,
) -> Result<Json<ControlBootstrap<T>>, ApiError> {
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
        preferences: read_person_preferences(store, principal).await?,
    }))
}
