use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
/// A 404 with `message`.
pub fn not_found(message: &str) -> ApiError {
    ApiError {
        status: StatusCode::NOT_FOUND,
        message: message.into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}
