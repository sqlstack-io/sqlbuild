//! Typed date and timestamp constants: authored ISO text checked against the calendar and its canonical form.

use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Timelike};
use regex::{Captures, Regex};
use sqlbuild_core::constants::DATETIME_SHAPE;
use sqlbuild_core::models::SqlValue;

use crate::sql_values::constants::{
    DATE_KIND, HOURS_OFFSET_LENGTH, MINUTES_TIME_LENGTH, NANOS_PER_SECOND, TIMESTAMP_KIND,
};

static SHAPE: LazyLock<Result<Regex, String>> =
    LazyLock::new(|| Regex::new(DATETIME_SHAPE).map_err(|error| error.to_string()));

/// The value `text` holds as a `kind` constant, or why it doesn't fit that type.
pub(crate) fn datetime_value(kind: &str, text: &str) -> Result<SqlValue, String> {
    let parts: Captures<'_> = SHAPE
        .as_ref()
        .map_err(Clone::clone)?
        .captures(text)
        .ok_or_else(|| format!("is not an ISO {kind} such as {}", example(kind)))?;
    let date: &str = &parts[1];
    let time: Option<&str> = parts.get(2).map(|time| time.as_str());
    let offset: Option<&str> = parts.get(3).map(|offset| offset.as_str());
    match (kind, time, offset) {
        (DATE_KIND, None, None) => NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .map(|day| SqlValue::Date(day.format("%Y-%m-%d").to_string()))
            .map_err(|_| format!("is not a calendar date: '{text}'")),
        (DATE_KIND, ..) => Err(format!(
            "has a time; a date constant holds only YYYY-MM-DD, so use type timestamp for '{text}'"
        )),
        (_, None, _) => Err(format!(
            "has no time; a {kind} constant needs one, such as {}",
            example(kind)
        )),
        (TIMESTAMP_KIND, Some(_), Some(_)) => Err(format!(
            "has a UTC offset, which a timestamp constant would drop; use type timestamptz for '{text}'"
        )),
        (TIMESTAMP_KIND, Some(time), None) => naive(date, time)
            .map(|moment| SqlValue::Timestamp(moment.format("%Y-%m-%d %H:%M:%S%.f").to_string()))
            .map_err(|_| format!("is not a valid date and time: '{text}'")),
        (_, Some(_), None) => Err(format!(
            "has no UTC offset; a timestamptz constant needs Z or +HH:MM, such as {}",
            example(kind)
        )),
        (_, Some(time), Some(offset)) => {
            let offset: String = utc_offset(offset);
            naive(date, time)
                .and_then(|moment| {
                    DateTime::parse_from_str(
                        &format!("{} {offset}", moment.format("%Y-%m-%d %H:%M:%S%.f")),
                        "%Y-%m-%d %H:%M:%S%.f %:z",
                    )
                    .map_err(|error| error.to_string())
                })
                .map(|moment| {
                    SqlValue::TimestampTz(moment.format("%Y-%m-%d %H:%M:%S%.f%:z").to_string())
                })
                .map_err(|_| format!("is not a valid date, time and offset: '{text}'"))
        }
    }
}

/// `date` and `time` as one naive date and time, seconds defaulting to zero; a 60th second is refused.
fn naive(date: &str, time: &str) -> Result<NaiveDateTime, String> {
    let seconds: &str = if time.len() == MINUTES_TIME_LENGTH {
        ":00"
    } else {
        ""
    };
    let moment: NaiveDateTime =
        NaiveDateTime::parse_from_str(&format!("{date} {time}{seconds}"), "%Y-%m-%d %H:%M:%S%.f")
            .map_err(|error| error.to_string())?;
    if moment.nanosecond() >= NANOS_PER_SECOND {
        return Err(format!("{time} is a leap second"));
    }
    Ok(moment)
}

/// `offset` as `+HH:MM`, from `Z`, `+HH`, `+HHMM` or `+HH:MM`.
fn utc_offset(offset: &str) -> String {
    match offset.replace(':', "").as_str() {
        "Z" => "+00:00".to_owned(),
        hours if hours.len() == HOURS_OFFSET_LENGTH => format!("{hours}:00"),
        digits => format!(
            "{}:{}",
            &digits[..HOURS_OFFSET_LENGTH],
            &digits[HOURS_OFFSET_LENGTH..]
        ),
    }
}

fn example(kind: &str) -> &'static str {
    match kind {
        DATE_KIND => "\"2025-01-01\"",
        TIMESTAMP_KIND => "\"2025-01-01 09:30:00\"",
        _ => "\"2025-01-01 09:30:00+00:00\"",
    }
}
