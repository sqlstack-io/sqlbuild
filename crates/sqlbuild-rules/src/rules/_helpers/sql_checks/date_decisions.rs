//! Fixed dates in comparisons: which quoted values read as a date, timestamp or timestamptz constant.

use std::sync::LazyLock;

use regex::Regex;
use sqlbuild_core::constants::DATETIME_SHAPE;

static SHAPE: LazyLock<Result<Regex, String>> =
    LazyLock::new(|| Regex::new(DATETIME_SHAPE).map_err(|error| error.to_string()));

/// The constant type `value`, the text between the quotes, would be declared with, or `None` when it isn't a fixed date.
pub(crate) fn fixed_date_kind(value: &str) -> Result<Option<&'static str>, String> {
    let shape: &Regex = SHAPE.as_ref().map_err(Clone::clone)?;
    Ok(shape
        .captures(value.trim())
        .map(|parts| match (parts.get(2), parts.get(3)) {
            (None, _) => "date",
            (Some(_), None) => "timestamp",
            (Some(_), Some(_)) => "timestamptz",
        }))
}
