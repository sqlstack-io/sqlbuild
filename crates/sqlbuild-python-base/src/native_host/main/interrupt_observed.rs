//! Whether Ctrl+C reached the current command, as far as its handler and watch have read already.

use crate::native_host::_helpers::interrupt;

/// Whether Ctrl+C reached the current command, as far as its handler and watch have read already. Unlike `interrupted`, it never waits for the watch, so a loop can ask it each time it wakes.
#[inline]
pub fn interrupt_observed() -> bool {
    interrupt::interrupt_observed()
}
