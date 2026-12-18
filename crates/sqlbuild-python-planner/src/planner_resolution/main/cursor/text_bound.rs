//! Render text cursor bounds for both input filters and watermark recovery.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use pyo3::PyResult;
use pyo3::exceptions::PyValueError;

/// The first representable instant at or after either edge of a half-open window.
pub(crate) fn text_bound(token: &str, format: &str) -> PyResult<String> {
    let iso = token.replace(' ', "T");
    let value = iso
        .parse::<NaiveDateTime>()
        .or_else(|_| DateTime::parse_from_rfc3339(&iso).map(|stamp| stamp.naive_utc()))
        .or_else(|_| iso.parse::<NaiveDate>().map(|day| day.into()))
        .map_err(|_| {
            PyValueError::new_err(format!(
                "invalid timestamp bound '{token}' for cursor_format '{format}'"
            ))
        })?;
    let step = if !format.contains("%H") && value.time() != NaiveTime::MIN {
        TimeDelta::days(1)
    } else if value.and_utc().timestamp_subsec_nanos() != 0 {
        TimeDelta::seconds(1)
    } else {
        TimeDelta::zero()
    };
    let value = value.checked_add_signed(step).ok_or_else(|| {
        PyValueError::new_err(format!("timestamp bound '{token}' exceeds cursor range"))
    })?;
    Ok(value.format(format).to_string())
}
