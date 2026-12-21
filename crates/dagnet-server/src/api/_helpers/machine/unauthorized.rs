use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
pub(crate) fn unauthorized() -> ApiError {
    ApiError {
        status: StatusCode::UNAUTHORIZED,
        message: "valid bearer credential required".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}
