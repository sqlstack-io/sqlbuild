//! A duration as a worker's messages say it.

use std::time::Duration;

/// `5m`, `90s` or `1h`: the largest whole unit.
pub fn spoken(duration: &Duration) -> String {
    let seconds: u64 = duration.as_secs();
    match seconds {
        0 => format!("{}ms", duration.as_millis()),
        seconds if seconds % 3_600 == 0 => format!("{}h", seconds / 3_600),
        seconds if seconds % 60 == 0 => format!("{}m", seconds / 60),
        seconds => format!("{seconds}s"),
    }
}
