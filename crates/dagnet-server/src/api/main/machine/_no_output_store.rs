use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;

/// A server started without an output store refuses output, saying why.
pub(in crate::api) fn no_output_store() -> ApiError {
    ApiError {
        status: StatusCode::SERVICE_UNAVAILABLE,
        message: "this server keeps no run output store".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}
