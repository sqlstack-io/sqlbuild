//! Add to the timings of the API request the current task serves, if it serves one.

use crate::health::_helpers::request_timings::REQUEST_TIMINGS;
use crate::health::models::RequestTimings;

/// Apply `note` to the current request's timings; outside a request, such as in background work, nothing is noted.
pub(crate) fn note_request(note: impl FnOnce(&RequestTimings)) {
    let _ = REQUEST_TIMINGS.try_with(|timings| note(timings));
}
