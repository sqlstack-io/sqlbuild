use crate::api::{
    main::{browser::_browser_cookie::browser_cookie, transport::_single_header::single_header},
    models::BrowserNames,
};
use axum::http::{HeaderMap, header};
pub(in crate::api) fn session_credentials(
    headers: &HeaderMap,
    names: BrowserNames,
) -> (&str, &str) {
    let cookie = browser_cookie(headers, names.session_cookie);
    let authorization = if headers.contains_key(header::AUTHORIZATION) {
        if headers.contains_key(header::COOKIE) {
            return ("", "");
        }
        single_header(headers, header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Session "))
    } else {
        cookie
    };
    (
        authorization.unwrap_or_default(),
        single_header(headers, names.csrf_header).unwrap_or_default(),
    )
}
