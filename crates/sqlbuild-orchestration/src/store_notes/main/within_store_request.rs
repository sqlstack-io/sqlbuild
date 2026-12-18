//! Serve one API request with store notes that the statements it runs add to.

use std::future::Future;
use std::sync::Arc;

use crate::store_notes::_helpers::store_request::STORE_REQUEST;
use crate::store_notes::models::StoreRequest;

/// Run `serve` so that the store statements and writer turns it takes are noted in `request`.
pub(crate) async fn within_store_request<T>(
    request: Arc<StoreRequest>,
    serve: impl Future<Output = T>,
) -> T {
    STORE_REQUEST.scope(request, serve).await
}
