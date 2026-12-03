//! Whether a string literal converts implicitly to a column's type family, as warehouses do.

use std::sync::LazyLock;

use regex::Regex;

use crate::semantic_checks::_helpers::explanation::messages::{compiled, pattern};
use crate::semantic_checks::constants::{
    CALENDAR_DATE_PATTERN, CLOCK_TIME_PATTERN, ISO_DATE_TIME_SHAPE_PATTERN,
};
use crate::semantic_checks::models::SemanticFailure;
use crate::type_system::models::TypeFamily;

static ISO_DATE_TIME_SHAPE: LazyLock<Result<Regex, String>> =
    LazyLock::new(|| compiled(ISO_DATE_TIME_SHAPE_PATTERN));
static CALENDAR_DATE: LazyLock<Result<Regex, String>> =
    LazyLock::new(|| compiled(CALENDAR_DATE_PATTERN));
static CLOCK_TIME: LazyLock<Result<Regex, String>> = LazyLock::new(|| compiled(CLOCK_TIME_PATTERN));

/// Strings a boolean column accepts.
const BOOLEAN_WORDS: [&str; 12] = [
    "true", "false", "t", "f", "yes", "no", "y", "n", "on", "off", "1", "0",
];
/// Temporal words a warehouse reads without digits.
const TEMPORAL_WORDS: [&str; 7] = [
    "infinity",
    "-infinity",
    "epoch",
    "today",
    "tomorrow",
    "yesterday",
    "now",
];

/// Whether `value` can't become a value of `family`; families other than numbers, times and booleans take any string.
pub(crate) fn unconvertible(value: &str, family: TypeFamily) -> Result<bool, SemanticFailure> {
    Ok(match family {
        TypeFamily::Integer | TypeFamily::Decimal | TypeFamily::Float => {
            value.trim().parse::<f64>().is_err()
        }
        TypeFamily::Date | TypeFamily::Timestamp | TypeFamily::Datetime => invalid_temporal(value)?,
        TypeFamily::Boolean => !BOOLEAN_WORDS.contains(&value.trim().to_ascii_lowercase().as_str()),
        TypeFamily::String | TypeFamily::Other => false,
    })
}

/// An impossible ISO date or time, or text with no digits that isn't a temporal word; other formats pass.
fn invalid_temporal(value: &str) -> Result<bool, SemanticFailure> {
    let value: &str = value.trim();
    let Some(shape) = pattern(&ISO_DATE_TIME_SHAPE)?.captures(value) else {
        return Ok(!value.chars().any(|character| character.is_ascii_digit())
            && !TEMPORAL_WORDS.contains(&value.to_ascii_lowercase().as_str()));
    };
    let clock: &Regex = pattern(&CLOCK_TIME)?;
    let invalid_time: bool = shape
        .get(1)
        .is_some_and(|time| !clock.is_match(time.as_str()));
    Ok(invalid_time || !pattern(&CALENDAR_DATE)?.is_match(value))
}
