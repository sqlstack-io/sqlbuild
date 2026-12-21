use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::response::Response;
use chrono::Utc;
use uuid::Uuid;

use crate::api::constants::RUNS_PATH_PREFIX;
use crate::health::models::ServerHealth;
use dagnet_api::api::constants::MAX_REFUSAL_REASON_CHARS;
use dagnet_api::api::models::{ApiErrorBody, ApiErrorCode, ErrorCause, ErrorReply};
use dagnet_store::causes::main::log_cause::log_cause;
pub(crate) fn error_reply(
    mut response: Response,
    (request_id, read): (Uuid, &str),
    health: &ServerHealth,
    redact_text: crate::api::types::RedactText,
) -> Response {
    let Some(ErrorReply { mut body, cause }) = response.extensions_mut().remove::<ErrorReply>()
    else {
        return response;
    };
    let Some(cause) = cause else {
        if !response.status().is_client_error()
            || matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
            )
        {
            return response;
        }
        body.request_id = Some(request_id);
        body.run_id = addressed_run(read);
        log_refusal(request_id, read, response.status(), (&body, redact_text));
        return rewritten(response, &body);
    };
    let cause = health.locate(cause);
    let since = health.control_failed(&cause, (Utc::now(), Some(request_id)));
    log_cause(Some(request_id), &cause);
    body.request_id = Some(request_id);
    body.error.clone_from(&cause.message);
    body.cause = Some(ErrorCause {
        case: cause.case,
        since,
    });
    rewritten(response, &body)
}

/// `response` with `body` in place of the body it had.
fn rewritten(response: Response, body: &ApiErrorBody) -> Response {
    let Ok(bytes) = serde_json::to_vec(body) else {
        return response;
    };
    let (mut parts, _) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(bytes))
}

/// The run a `/api/runs/{run_id}/...` request addresses.
fn addressed_run(read: &str) -> Option<Uuid> {
    let (_, path) = read.split_once(' ')?;
    let segment = path.strip_prefix(RUNS_PATH_PREFIX)?.split('/').next()?;
    let Ok(run_id) = Uuid::parse_str(segment) else {
        return None;
    };
    Some(run_id)
}

/// One log line for a refused request, naming the request, what it asked, its code, field and run, and the redacted start of its reason; a wrong-shaped body's reason can quote request values, so it is left out.
fn log_refusal(
    request_id: Uuid,
    read: &str,
    status: StatusCode,
    (body, redact_text): (&ApiErrorBody, crate::api::types::RedactText),
) {
    let detail: String = [
        body.code.map(|code| format!("code {}", code.as_str())),
        body.field.as_ref().map(|field| format!("field {field}")),
        body.run_id.map(|run_id| format!("run {run_id}")),
    ]
    .into_iter()
    .flatten()
    .map(|part| format!(", {part}"))
    .collect();
    if body.code == Some(ApiErrorCode::WrongShape) {
        eprintln!(
            "Refused {read} with HTTP {} (request {request_id}{detail}): the body doesn't have the shape this route takes",
            status.as_u16()
        );
        return;
    }
    eprintln!(
        "Refused {read} with HTTP {} (request {request_id}{detail}): {}",
        status.as_u16(),
        redact_text(
            &body
                .error
                .chars()
                .take(MAX_REFUSAL_REASON_CHARS)
                .collect::<String>()
        )
    );
}
