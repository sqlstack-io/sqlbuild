use crate::api::main::transport::_single_header::single_header;
use axum::http::{HeaderMap, header};
/// The key in a single `Authorization: Bearer …` header; a proxy's own bearer token is no key.
pub(crate) fn presented_key<'a>(headers: &'a HeaderMap, prefix: &str) -> Option<&'a str> {
    single_header(headers, header::AUTHORIZATION.as_str())?
        .strip_prefix("Bearer ")
        .filter(|credential| credential.starts_with(prefix))
}
