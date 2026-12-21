use axum::{
    http::{HeaderValue, header},
    response::Response,
};
use dagnet_api::api::errors::ApiError;
use dagnet_store::store::errors::ControlError;
pub(in crate::api) fn set_cookie(
    response: &mut Response,
    (name, value): (&str, &str),
    max_age: i64,
    (http_only, same_site): (bool, &str),
) -> Result<(), ApiError> {
    let attributes = if http_only { "; HttpOnly" } else { "" };
    let mut cookie = HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; Secure; SameSite={same_site}; Max-Age={max_age}{attributes}"
    ))
    .map_err(|_| ControlError::Invalid("could not encode a session cookie".into()))?;
    cookie.set_sensitive(true);
    response.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(())
}
