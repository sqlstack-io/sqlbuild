use crate::api::models::DevelopmentAuthorities;
use axum::{
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::Response,
};
use dagnet_api::api::errors::ApiError;
use std::sync::Arc;
/// Reject browser cross-origin and DNS-rebinding requests on the disabled-auth listener.
pub(crate) async fn local_request(
    State(accepted): State<Arc<DevelopmentAuthorities>>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let valid_host = request.headers().get(header::HOST).is_some_and(|value| {
        value.to_str().is_ok_and(|host| {
            accepted
                .hosts
                .iter()
                .any(|allowed| host.eq_ignore_ascii_case(allowed))
        })
    });
    let valid_origin = request.headers().get(header::ORIGIN).is_none_or(|value| {
        value.to_str().is_ok_and(|origin| {
            accepted
                .origins
                .iter()
                .any(|allowed| origin.eq_ignore_ascii_case(allowed))
        })
    });
    if !valid_host || !valid_origin {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "development API requires a local authority and origin".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(next.run(request).await)
}
