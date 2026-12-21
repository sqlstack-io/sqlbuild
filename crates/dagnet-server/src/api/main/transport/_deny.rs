use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dagnet_api::api::{errors::ApiError, models::AuthenticationDenial};
use dagnet_auth::credentials::models::AuditContext;
/// Anonymous denials are not durably audited; the response names the request.
pub(in crate::api) fn deny(context: &AuditContext) -> Result<Response, ApiError> {
    Ok((
        StatusCode::UNAUTHORIZED,
        Json(AuthenticationDenial {
            error: "authentication rejected".into(),
            request_id: context.request_id,
        }),
    )
        .into_response())
}
