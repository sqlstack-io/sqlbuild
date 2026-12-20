//! Note that the current render waits for a relation's inferred columns.

use crate::compile_context::_helpers::pending_columns;

/// Note that the current render waits for `(kind, name)`'s inferred columns; the first note wins.
#[inline]
pub fn set_pending_columns(kind: &str, name: &str) {
    pending_columns::set_pending_columns(kind, name);
}
