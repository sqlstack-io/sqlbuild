//! The runtime the scheduler loop runs on.

use crate::native_commands::constants::SCHEDULER_THREAD_STACK;

/// A multi-thread runtime with room for the scheduler's launch path, unless `RUST_MIN_STACK` is set.
pub(crate) fn scheduler_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    let _ = builder.enable_all();
    if std::env::var_os("RUST_MIN_STACK").is_none() {
        let _ = builder.thread_stack_size(SCHEDULER_THREAD_STACK);
    }
    builder.build()
}
