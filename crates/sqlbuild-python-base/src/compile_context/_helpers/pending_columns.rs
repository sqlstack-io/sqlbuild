//! The `ctx.columns` read whose inferred columns the current model render waits for.

use std::sync::{Mutex, PoisonError};

/// The `(kind, name)` a render stopped on because its columns are inferred later, if any.
static PENDING: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Note that the current render waits for `(kind, name)`'s inferred columns.
pub(crate) fn set_pending_columns(kind: &str, name: &str) {
    let mut slot = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_none() {
        *slot = Some((kind.to_owned(), name.to_owned()));
    }
}

/// Take the read the current render waits for, clearing it.
pub(crate) fn take_pending_columns() -> Option<(String, String)> {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}
