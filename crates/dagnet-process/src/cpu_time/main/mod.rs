//! Process CPU time on Windows, which reports it only through `GetProcessTimes`.

#[cfg(windows)]
pub mod process_cpu_time;
