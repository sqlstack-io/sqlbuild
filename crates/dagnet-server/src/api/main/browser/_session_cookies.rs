use crate::api::{main::browser::_set_cookie::set_cookie, models::BrowserNames};
use axum::response::Response;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::{constants::PASSWORD_SESSION_SECONDS, models::IssuedSession};
pub(in crate::api) fn session_cookies(
    mut response: Response,
    session: &IssuedSession,
    names: BrowserNames,
) -> Result<Response, ApiError> {
    set_cookie(
        &mut response,
        (names.session_cookie, &session.bearer),
        PASSWORD_SESSION_SECONDS,
        (true, "Strict"),
    )?;
    set_cookie(
        &mut response,
        (names.csrf_cookie, &session.csrf),
        PASSWORD_SESSION_SECONDS,
        (false, "Strict"),
    )?;
    Ok(response)
}
