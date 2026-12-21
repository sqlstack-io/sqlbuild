use crate::api::main::transport::_single_header::single_header;
use axum::http::{HeaderMap, header};
/// A CLI session header; other `Authorization` schemes, such as a proxy's own, are not sessions.
pub(in crate::api) fn session_header(headers: &HeaderMap) -> bool {
    single_header(headers, header::AUTHORIZATION.as_str())
        .is_some_and(|value| value.starts_with("Session "))
}
