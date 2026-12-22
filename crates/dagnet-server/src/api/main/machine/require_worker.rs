use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use uuid::Uuid;
pub fn require_worker(identity: &TokenIdentity, run_id: Uuid) -> Result<Uuid, ApiError> {
    if let CredentialScope::Run {
        run_id: permitted,
        claim_id,
    } = identity.scope
        && permitted == run_id
    {
        return Ok(claim_id);
    }
    Err(ApiError {
        status: StatusCode::FORBIDDEN,
        message: "credential does not authorize this run".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    })
}
