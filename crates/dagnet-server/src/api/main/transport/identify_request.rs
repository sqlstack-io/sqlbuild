//! Give every request an ID, log each refusal with its reason, and finish each error response with its ID and its control database cause.

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use crate::api::constants::REQUEST_ID_HEADER;
use crate::api::models::RequestId;
use crate::health::models::ServerHealth;
use dagnet_store::causes::main::log_read_timeout::log_read_timeout;

/// Name every request in `x-request-id`; a request refused with a 4xx other than 401, 403 or 404 is logged with what it asked and why, and its body names its request and the run its path addresses; an error the control database's unavailability caused also names it, its cause and since when in the body, and is recorded and logged. A read stopped at the statement limit is logged by what it read.
pub async fn identify_request(
    State((health, redact_text)): State<(ServerHealth, crate::api::types::RedactText)>,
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
    crate::api::_helpers::transport::error_reply::error_reply(
        response,
        (request_id, &read),
        &health,
        redact_text,
    )
}
