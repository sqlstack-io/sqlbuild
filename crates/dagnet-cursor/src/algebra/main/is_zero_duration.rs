//! `is_zero_duration`: whether a duration string like `0d` spells zero.

use crate::algebra::_helpers::durations::{duration_groups, is_zero};

/// Whether `value` is a duration whose units are all zero, which `parse_duration` returns as `None`.
#[must_use]
pub fn is_zero_duration(value: &str) -> bool {
    duration_groups(value).is_some_and(|groups| groups.iter().all(|digits| is_zero(digits)))
}
