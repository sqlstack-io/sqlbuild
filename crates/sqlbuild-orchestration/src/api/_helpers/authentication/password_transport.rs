//! Browser credentials use host-only cookies; peer identity never comes from forwarded headers.
use crate::api::{constants::BROWSER_NAMES, models::ExternalIdentityResponse};
use axum::{
    Json,
    response::{IntoResponse, Response},
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::IssuedSession;
use dagnet_server::api::main::browser::session_cookies::session_cookies;
pub(crate) fn external_session(session: IssuedSession) -> Result<Response, ApiError> {
    let response = Json(ExternalIdentityResponse {
        principal_id: session.identity.principal_id,
        session_id: session.identity.session_id,
        expires_at: session.identity.expires_at,
        csrf_token: session.csrf.clone(),
    })
    .into_response();
    session_cookies(response, &session, BROWSER_NAMES)
}
