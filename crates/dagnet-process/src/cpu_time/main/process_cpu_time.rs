//! The user and kernel CPU time every thread of this process has used, from `GetProcessTimes`.

use std::time::Duration;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use crate::cpu_time::constants::FILETIME_TICK_NANOS;

/// The user and kernel CPU time every thread of this process has used, or `None` when Windows doesn't report it.
#[allow(unsafe_code)]
pub fn process_cpu_time() -> Option<Duration> {
    let empty: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (empty, empty, empty, empty);
    // SAFETY: the current-process pseudo-handle needs no closing, and each pointer is a live FILETIME this call fills.
    let reported = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    (reported != 0).then(|| ticks(kernel) + ticks(user))
}

fn ticks(time: FILETIME) -> Duration {
    let count: u64 = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Duration::from_nanos(count.saturating_mul(FILETIME_TICK_NANOS))
}
