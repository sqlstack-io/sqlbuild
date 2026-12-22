use crate::api::_helpers::machine::unauthorized::unauthorized;
use axum::http::{HeaderMap, header};
use dagnet_api::api::errors::ApiError;
pub(in crate::api) fn bearer(headers: &HeaderMap) -> Result<&str, ApiError> {
    headers
        .get(header::AUTHORIZATION)
        .ok_or_else(unauthorized)?
        .to_str()
        .map_err(|_| unauthorized())?
        .strip_prefix("Bearer ")
        .ok_or_else(unauthorized)
}
