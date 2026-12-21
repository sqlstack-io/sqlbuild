//! Time every routed API request; log one that runs past the server's limit with where its time went, and record one past the Recall threshold.

use std::sync::{Arc, PoisonError};
use std::time::Instant;

use axum::body::HttpBody;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::health::models::{RequestRecording, TimedRequest};
use dagnet_server::api::models::RequestId;
use dagnet_server::health::main::within_request::within_request;
use dagnet_server::health::models::RequestTimings;

/// Run `request` with fresh timings that the code it runs adds to, and log or record it when it takes `recording`'s limits or longer, even if its client goes away first; sending the response body after the handler returns it is not counted.
pub(crate) async fn time_request(
    State(recording): State<RequestRecording>,
    request: Request,
    next: Next,
) -> Response {
    let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
    *timings
        .store
        .route
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    let mut timed = TimedRequest {
        recording,
        started: Instant::now(),
        requested_at: chrono::Utc::now(),
        asked: (
            request.method().to_string(),
            request.uri().path().to_owned(),
            request.extensions().get::<RequestId>().map(|id| id.0),
        ),
        timings: Arc::clone(&timings),
        answered: None,
    };
    let response: Response = within_request(timings, next.run(request)).await;
    timed.answered = Some((
        response.status().as_u16(),
        response.body().size_hint().exact(),
    ));
    response
}
