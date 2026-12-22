use crate::api::constants::MAX_RUN_CHANGE_BATCH;
use crate::api::main::machine::require_worker::require_worker;
use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use uuid::Uuid;

/// Authenticate before checking the batch bound, then bind every event to this worker's claim.
pub fn require_reports(
    identity: &TokenIdentity,
    run_id: Uuid,
    mut reports: impl ExactSizeIterator<Item = (Uuid, Option<Uuid>)>,
) -> Result<Uuid, ApiError> {
    let claim_id = require_worker(identity, run_id)?;
    if reports.len() > MAX_RUN_CHANGE_BATCH {
        return Err(ApiError {
            status: StatusCode::BAD_REQUEST,
            message: format!(
                "a batch holds at most {MAX_RUN_CHANGE_BATCH} changes, not {}",
                reports.len()
            ),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    if reports.any(|scope| scope != (run_id, Some(claim_id))) {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "report does not match the authenticated run and claim".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(claim_id)
}
