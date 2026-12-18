//! Fixed dates in comparisons: which quoted values read as a calendar date or a date and time.

use std::sync::LazyLock;

use regex::Regex;

/// `YYYY-MM-DD`, optionally with a time and then a UTC offset, the shapes a date, timestamp or timestamptz constant accepts; unit names and format strings never match.
const DATE_SHAPE: &str = r"^\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2}(?:\.\d{1,6})?)?(?: ?(?:Z|[+-]\d{2}(?::?\d{2})?))?)?$";
/// The UTC offset at the end of a date and time, which points the fix at a timestamptz constant.
const OFFSET_SHAPE: &str = r"(?:Z|[+-]\d{2}(?::?\d{2})?)$";

static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(DATE_SHAPE).expect("valid date shape"));
static OFFSET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(OFFSET_SHAPE).expect("valid offset shape"));

/// Whether `value`, the text between the quotes, is a fixed date or date and time.
pub(crate) fn is_date_shaped(value: &str) -> bool {
    DATE.is_match(value.trim())
}

/// The constant type a fixed date should be declared with: date, timestamp or timestamptz.
pub(crate) fn constant_type(value: &str) -> &'static str {
    let value: &str = value.trim();
    if value.len() == "YYYY-MM-DD".len() {
        "date"
    } else if OFFSET.is_match(&value["YYYY-MM-DD".len()..]) {
        "timestamptz"
    } else {
        "timestamp"
    }
}
