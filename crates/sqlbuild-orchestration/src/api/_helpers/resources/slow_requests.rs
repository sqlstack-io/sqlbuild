//! Time every routed API request, and log one that runs past the server's limit with where its time went.

use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use axum::body::HttpBody;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::api::models::RequestId;
use crate::health::main::log_slow_request::log_slow_request;
use crate::health::main::within_request::within_request;
use crate::health::models::{RequestTimings, SlowRequestLimit};

/// Run `request` with fresh timings that the code it runs adds to, and log it when it takes `limit` or longer; the time a streamed body takes after its first bytes is not counted.
pub(crate) async fn time_request(
    State(SlowRequestLimit(limit)): State<SlowRequestLimit>,
    request: Request,
    next: Next,
) -> Response {
    let timings: Arc<RequestTimings> = Arc::new(RequestTimings::default());
    *timings.route.lock().unwrap_or_else(PoisonError::into_inner) = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    let method: String = request.method().to_string();
    let path: String = request.uri().path().to_owned();
    let request_id = request.extensions().get::<RequestId>().map(|id| id.0);
    let started: Instant = Instant::now();
    let response: Response = within_request(Arc::clone(&timings), next.run(request)).await;
    let took: Duration = started.elapsed();
    if took >= limit {
        let bytes: Option<u64> = response.body().size_hint().exact();
        log_slow_request(
            (&method, &path, request_id),
            (response.status().as_u16(), bytes, took),
            &timings,
        );
    }
    response
}
