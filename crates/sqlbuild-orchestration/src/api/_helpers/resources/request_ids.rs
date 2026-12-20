//! Give every request an ID, log each refusal with its reason, and finish each error response with its ID and its control database cause.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use chrono::Utc;
use sqlbuild_core::redaction::main::redact_text::redact_text;
use uuid::Uuid;

use crate::api::constants::{REQUEST_ID_HEADER, RUNS_PATH_PREFIX};
use crate::api::models::RequestId;
use crate::health::models::ServerHealth;
use dagnet_api::api::constants::MAX_REFUSAL_REASON_CHARS;
use dagnet_api::api::models::{ApiErrorBody, ApiErrorCode, ErrorCause, ErrorReply};
use dagnet_store::causes::main::log_cause::log_cause;
use dagnet_store::causes::main::log_read_timeout::log_read_timeout;

/// Name every request in `x-request-id`; a request refused with a 4xx other than 401, 403 or 404 is logged with what it asked and why, and its body names its request and the run its path addresses; an error the control database's unavailability caused also names it, its cause and since when in the body, and is recorded and logged. A read stopped at the statement limit is logged by what it read.
pub(crate) async fn identify_request(
    State(health): State<ServerHealth>,
    mut request: Request,
    next: Next,
) -> Response {
    let request_id: Uuid = Uuid::now_v7();
    request.extensions_mut().insert(RequestId(request_id));
    let read = format!("{} {}", request.method(), request.uri().path());
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&request_id.to_string()) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    if response.status() == StatusCode::GATEWAY_TIMEOUT {
        log_read_timeout(request_id, &read);
    }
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
        body.run_id = addressed_run(&read);
        log_refusal(request_id, &read, response.status(), &body);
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
fn log_refusal(request_id: Uuid, read: &str, status: StatusCode, body: &ApiErrorBody) {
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
