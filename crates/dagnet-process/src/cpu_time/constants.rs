//! Fixed units of the platform clocks.

/// How long one Windows `FILETIME` tick is.
#[cfg(windows)]
pub(crate) const FILETIME_TICK_NANOS: u64 = 100;
