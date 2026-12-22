use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use uuid::Uuid;
pub fn require_location(identity: &TokenIdentity, location_id: Uuid) -> Result<(), ApiError> {
    if identity.scope != (CredentialScope::Location { location_id }) {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "credential does not authorize this location".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(())
}
