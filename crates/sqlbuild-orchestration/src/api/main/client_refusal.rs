//! What a non-success answer says: a refusal as invalid or conflicting keeps the reason the server gave.

use reqwest::StatusCode;

use crate::api::constants::MAX_REFUSAL_REASON_CHARS;
use crate::api::errors::ClientError;
use crate::api::models::ApiErrorBody;

/// The error for `response`, which did not succeed: `Refused` with the server's reason for a 400 or 409 that gives one, else `Rejected`.
pub(crate) async fn client_refusal(response: reqwest::Response) -> ClientError {
    let status = response.status();
    if !matches!(status, StatusCode::BAD_REQUEST | StatusCode::CONFLICT) {
        return ClientError::Rejected(status);
    }
    match response.json::<ApiErrorBody>().await {
        Ok(body) => ClientError::Refused {
            status,
            reason: body.error.chars().take(MAX_REFUSAL_REASON_CHARS).collect(),
        },
        Err(_) => ClientError::Rejected(status),
    }
}
