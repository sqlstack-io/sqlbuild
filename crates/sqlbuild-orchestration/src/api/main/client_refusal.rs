//! What a non-success answer says: a refusal of the request keeps the reason, code, field and request ID the server gave.

use reqwest::StatusCode;

use crate::api::constants::{BUSY_STORE_CASES, MAX_REFUSAL_REASON_CHARS};
use crate::api::errors::ClientError;
use crate::api::models::ApiErrorBody;

/// The error for `response`, which did not succeed: `Refused` with the server's reason for a 400, 409, 413, 415 or 422 that gives one as JSON, `Busy` for a 503 that names a busy control database, else `Rejected`. An older server's plain-text 422 stays `Rejected`, which callers read as an older server.
pub(crate) async fn client_refusal(response: reqwest::Response) -> ClientError {
    let status = response.status();
    if status == StatusCode::SERVICE_UNAVAILABLE {
        return busy_store(response).await;
    }
    if !matches!(
        status,
        StatusCode::BAD_REQUEST
            | StatusCode::CONFLICT
            | StatusCode::PAYLOAD_TOO_LARGE
            | StatusCode::UNSUPPORTED_MEDIA_TYPE
            | StatusCode::UNPROCESSABLE_ENTITY
    ) {
        return ClientError::Rejected(status);
    }
    match response.json::<ApiErrorBody>().await {
        Ok(body) => ClientError::Refused {
            status,
            reason: body.error.chars().take(MAX_REFUSAL_REASON_CHARS).collect(),
            code: body.code,
            field: body.field,
            request_id: body.request_id,
        },
        Err(_) => ClientError::Rejected(status),
    }
}

/// `Busy` for a 503 whose body names a busy control database, else `Rejected`: a database that is down, a proxy's 503 or an older server's.
async fn busy_store(response: reqwest::Response) -> ClientError {
    match response.json::<ApiErrorBody>().await {
        Ok(ApiErrorBody {
            error,
            cause: Some(cause),
            ..
        }) if BUSY_STORE_CASES.contains(&cause.case) => ClientError::Busy {
            case: cause.case,
            reason: error.chars().take(MAX_REFUSAL_REASON_CHARS).collect(),
        },
        Ok(_) | Err(_) => ClientError::Rejected(StatusCode::SERVICE_UNAVAILABLE),
    }
}
