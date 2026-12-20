//! Bounds of writing Recall rows to the control store.

/// Keep even dense Recall events below SQLite's bind limit and bound named-parameter lookup costs.
pub(crate) const WORKER_ROWS_PER_INSERT: usize = 64;
