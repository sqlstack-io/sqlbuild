//! Serve one API request with timings that the code it runs adds to.

use std::future::Future;
use std::sync::Arc;

use crate::health::_helpers::request_timings::REQUEST_TIMINGS;
use crate::health::models::RequestTimings;

/// Run `serve` so that store statements and snapshot reads it makes are noted in `timings`.
pub(crate) async fn within_request<T>(
    timings: Arc<RequestTimings>,
    serve: impl Future<Output = T>,
) -> T {
    REQUEST_TIMINGS.scope(timings, serve).await
}
