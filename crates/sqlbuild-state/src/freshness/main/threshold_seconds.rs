//! `threshold_seconds`: an age policy threshold in seconds.

use crate::freshness::_helpers::durations::single_unit_seconds;

/// The seconds `age_status` compares an age with, such as 7200 for `2h`, saturating at `u64::MAX`; `None` for a threshold it refuses.
#[must_use]
pub fn threshold_seconds(threshold: &str) -> Option<u64> {
    let seconds = single_unit_seconds(threshold)?;
    Some(seconds.map_or(u64::MAX, |seconds| {
        u64::try_from(seconds).unwrap_or(u64::MAX)
    }))
}
