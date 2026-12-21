//! `parse_duration`: the units of a duration string like `1y6mo`, `30d` or `6h`.

use crate::algebra::_helpers::durations::{duration_groups, is_zero};
use crate::algebra::models::DurationDigits;

/// Each unit's digits, `"0"` when absent, if `value` fully matches and is not zero.
#[must_use]
pub fn parse_duration(value: &str) -> Option<DurationDigits> {
    let groups: Vec<String> = duration_groups(value)?;
    if groups.iter().all(|digits| is_zero(digits)) {
        return None;
    }
    let mut parts = groups.into_iter();
    let mut next = || parts.next().unwrap_or_default();
    Some(DurationDigits {
        years: next(),
        months: next(),
        days: next(),
        hours: next(),
        minutes: next(),
        seconds: next(),
    })
}
