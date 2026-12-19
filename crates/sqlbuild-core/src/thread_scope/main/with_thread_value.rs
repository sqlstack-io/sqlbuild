//! Run one call with a thread-local slot holding a value, restoring what it held before.

use std::cell::RefCell;
use std::thread::LocalKey;

use crate::thread_scope::models::SlotRestore;

/// Run `run` with `slot` holding `value`, then put back what it held before, also when `run` panics. The value `run` leaves is dropped after the slot is released, so its drop may use the slot.
pub fn with_thread_value<S: 'static, T>(
    slot: &'static LocalKey<RefCell<S>>,
    value: S,
    run: impl FnOnce() -> T,
) -> T {
    let _restore: SlotRestore<S> = SlotRestore {
        slot,
        previous: Some(slot.with(|current| current.replace(value))),
    };
    run()
}
