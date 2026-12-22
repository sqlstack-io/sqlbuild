use crate::api::{
    main::{
        browser::_session_credentials::session_credentials,
        transport::_single_header::single_header,
    },
    models::BrowserNames,
};
use axum::{
    extract::Request,
    http::{StatusCode, header},
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, SessionAccess};
pub(crate) fn browser_credentials(
    request: &Request,
    names: BrowserNames,
) -> Result<(AuditContext, &str, SessionAccess<'_>), ApiError> {
    let context = request
        .extensions()
        .get::<AuditContext>()
        .cloned()
        .ok_or_else(|| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "trusted authentication context is unavailable".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?;
    let access =
        if request.method().is_safe() || request.headers().contains_key(header::AUTHORIZATION) {
            SessionAccess::Read
        } else {
            SessionAccess::Write {
                csrf: single_header(request.headers(), names.csrf_header).unwrap_or_default(),
            }
        };
    Ok((
        context,
        session_credentials(request.headers(), names).0,
        access,
    ))
}
