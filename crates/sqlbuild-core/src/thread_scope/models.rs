//! What a scoped call puts back in its thread-local slot.

use std::cell::RefCell;
use std::thread::LocalKey;

/// The value a slot held before a scoped call, put back when the call returns or unwinds.
#[derive(Debug)]
pub(crate) struct SlotRestore<S: 'static> {
    pub(crate) slot: &'static LocalKey<RefCell<S>>,
    pub(crate) previous: Option<S>,
}

impl<S: 'static> Drop for SlotRestore<S> {
    fn drop(&mut self) {
        let Some(previous) = self.previous.take() else {
            return;
        };
        let replaced: S = self.slot.with(|current| current.replace(previous));
        drop(replaced);
    }
}
