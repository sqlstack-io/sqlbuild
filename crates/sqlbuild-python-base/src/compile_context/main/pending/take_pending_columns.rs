//! Take the read the current render waits for.

use crate::compile_context::_helpers::pending_columns;

/// Take the `(kind, name)` the current render waits for, clearing it.
#[inline]
pub fn take_pending_columns() -> Option<(String, String)> {
    pending_columns::take_pending_columns()
}
