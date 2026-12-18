//! What the control store notes about the API request the current task serves.

use std::sync::Arc;

use crate::store_notes::models::StoreRequest;

tokio::task_local! {
    /// The API request the current task serves; unset outside a request, such as in a background plan.
    pub(crate) static STORE_REQUEST: Arc<StoreRequest>;
}
