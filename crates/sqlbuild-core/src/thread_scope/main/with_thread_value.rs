//! Run one call with a thread-local slot holding a value, restoring what it held before.

use std::cell::RefCell;
use std::thread::LocalKey;

/// Run `run` with `slot` holding `value`, then put back what it held before.
pub fn with_thread_value<S: 'static, T>(
    slot: &'static LocalKey<RefCell<S>>,
    value: S,
    run: impl FnOnce() -> T,
) -> T {
    let previous: S = slot.with(|current| current.replace(value));
    let result: T = run();
    slot.with(|current| *current.borrow_mut() = previous);
    result
}
