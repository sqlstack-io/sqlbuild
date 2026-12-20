//! Serve one API request with timings that the code it runs adds to.

use std::future::Future;
use std::sync::Arc;

use crate::health::_helpers::request_timings::REQUEST_TIMINGS;
use crate::health::models::RequestTimings;
use dagnet_store::store_notes::main::within_store_request::within_store_request;

/// Run `serve` so that store statements and snapshot reads it makes are noted in `timings`.
pub(crate) async fn within_request<T>(
    timings: Arc<RequestTimings>,
    serve: impl Future<Output = T>,
) -> T {
    let store = Arc::clone(&timings.store);
    REQUEST_TIMINGS
        .scope(timings, within_store_request(store, serve))
        .await
}
