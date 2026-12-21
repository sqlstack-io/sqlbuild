//! Time the handler separately from streaming its response body.

use std::sync::{Arc, PoisonError};
use std::time::Instant;

use axum::body::HttpBody;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::api::models::RequestId;
use crate::health::main::within_request::within_request;
use crate::health::models::RequestTimings;
use crate::health::models::TimedRequest;

/// The host receives the path without its query string and the status only when answered.
pub async fn time_request<R: crate::health::types::RequestRecorder>(
    State(recording): State<R>,
    request: Request,
    next: Next,
) -> Response {
    let mut timed = start_request(recording, &request);
    let response = within_request(Arc::clone(&timed.timings), next.run(request)).await;
    timed.answered = Some((
        response.status().as_u16(),
        response.body().size_hint().exact(),
    ));
    response
}

fn start_request<R: crate::health::types::RequestRecorder>(
    recording: R,
    request: &Request,
) -> TimedRequest<R> {
    let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
    *timings
        .store
        .route
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    TimedRequest {
        recording,
        started: Instant::now(),
        requested_at: chrono::Utc::now(),
        asked: (
            request.method().to_string(),
            request.uri().path().to_owned(),
            request.extensions().get::<RequestId>().map(|id| id.0),
        ),
        timings,
        answered: None,
    }
}
