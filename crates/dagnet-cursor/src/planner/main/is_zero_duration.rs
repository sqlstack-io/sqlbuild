//! `is_zero_duration`: whether a duration string like `0d` spells zero, as a rolling window's lookback may.

use crate::algebra::main::parse_duration::parse_duration;

/// Whether `value` is a duration whose units are all zero, which `parse_duration` returns as `None`: it does not parse, but parses once each zero digit reads one, as text that is no duration still would not.
#[must_use]
pub fn is_zero_duration(value: &str) -> bool {
    parse_duration(value).is_none() && parse_duration(&value.replace('0', "1")).is_some()
}
