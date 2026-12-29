//! Wait for a load's session closes before the load returns to Python.

use crate::sessions::_helpers::closes::join_closes;
use crate::sessions::models::SessionCloses;

/// Wait for every session close in `closes`; the caller must not hold the GIL, since each close calls into Python.
pub fn join_session_closes(closes: &SessionCloses) {
    join_closes(closes);
}
