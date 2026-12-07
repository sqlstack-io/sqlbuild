//! Give every request an ID, log each refusal with its reason, and finish each error response with its ID and its control database cause.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use chrono::Utc;
use sqlbuild_core::redaction::main::redact_text::redact_text;
use uuid::Uuid;

use crate::api::constants::{MAX_REFUSAL_REASON_CHARS, REQUEST_ID_HEADER};
use crate::api::models::{ErrorCause, ErrorReply, RequestId};
use crate::health::main::log_cause::log_cause;
use crate::health::main::log_read_timeout::log_read_timeout;
use crate::health::models::ServerHealth;

/// Name every request in `x-request-id`; a request refused as invalid or conflicting is logged with what it asked and why; an error the control database's unavailability caused also names it, its cause and since when in the body, and is recorded and logged. A read stopped at the statement limit is logged by what it read.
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
        if matches!(
            response.status(),
            StatusCode::BAD_REQUEST | StatusCode::CONFLICT
        ) {
            log_refusal(request_id, &read, response.status(), &body.error);
        }
        return response;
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
    let Ok(bytes) = serde_json::to_vec(&body) else {
        return response;
    };
    let (mut parts, _) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(bytes))
}

/// One log line for a request refused as invalid or conflicting, naming the request, what it asked and the redacted start of its reason.
fn log_refusal(request_id: Uuid, read: &str, status: StatusCode, reason: &str) {
    eprintln!(
        "Refused {read} with HTTP {} (request {request_id}): {}",
        status.as_u16(),
        redact_text(
            &reason
                .chars()
                .take(MAX_REFUSAL_REASON_CHARS)
                .collect::<String>()
        )
    );
}
