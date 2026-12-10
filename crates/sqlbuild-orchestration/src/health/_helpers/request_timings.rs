//! The timings of the API request the current task serves.

use std::sync::Arc;

use crate::health::models::RequestTimings;

tokio::task_local! {
    /// The timings of the API request the current task serves; unset outside a request, such as in a background plan.
    pub(crate) static REQUEST_TIMINGS: Arc<RequestTimings>;
}
