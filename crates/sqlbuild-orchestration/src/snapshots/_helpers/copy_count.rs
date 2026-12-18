//! Test-only counts of the whole-snapshot copies the server makes, process-wide for a measurement that runs alone in its own process, and of the node definitions one task decodes.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

tokio::task_local! {
    /// The node definitions decoded so far for a task that counts them, outside the shared whole-snapshot decode.
    pub(crate) static DECODED: Cell<usize>;
}

/// Whole snapshots decoded, catalogs built from one, and node-state bodies serialized, in that order.
pub(crate) static COPIES: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// The index in [`COPIES`] of a whole-snapshot decode.
pub(crate) const DECODED_SNAPSHOT: usize = 0;
/// The index in [`COPIES`] of a catalog built from a decoded snapshot.
pub(crate) const BUILT_CATALOG: usize = 1;
/// The index in [`COPIES`] of a serialized node-state body.
pub(crate) const STATES_BODY: usize = 2;

/// Count one copy of `kind`.
pub(crate) fn count_copy(kind: usize) {
    COPIES[kind].fetch_add(1, Ordering::SeqCst);
}

/// The copies made since the last call, which starts the next count.
pub(crate) fn take_copies() -> [usize; 3] {
    COPIES
        .each_ref()
        .map(|count| count.swap(0, Ordering::SeqCst))
}

/// Count `nodes` decoded definitions when the current task counts them.
pub(crate) fn count_decoded(nodes: usize) {
    let _ = DECODED.try_with(|count| count.set(count.get() + nodes));
}
