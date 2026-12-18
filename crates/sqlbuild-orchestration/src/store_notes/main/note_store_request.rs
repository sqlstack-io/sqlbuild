//! Note a control store statement or writer turn against the API request the current task serves.

use crate::store_notes::_helpers::store_request::STORE_REQUEST;
use crate::store_notes::models::StoreRequest;

/// Apply `note` to the current request's store notes; outside a request nothing is noted.
pub(crate) fn note_store_request(note: impl FnOnce(&StoreRequest)) {
    let _ = STORE_REQUEST.try_with(|request| note(request));
}
