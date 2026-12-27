//! A timestamp cursor bound written with a UTC offset, as the UTC instant it names.

use crate::model_validation::_helpers::cursor_bounds::ISOFORMAT_PYTHON_MINOR;
use crate::model_validation::_helpers::isoformat::{at_utc, datetime_fromisoformat, utc_isoformat};
use crate::model_validation::errors::IsoError;

/// `text`'s UTC instant in ISO form when it is a timestamp with a non-zero UTC offset, since the planner compares a bound by its instant and some warehouses drop the offset from a timestamp literal; `None` keeps `text` as written.
pub fn utc_cursor_bound(text: &str) -> Option<String> {
    let parsed = match datetime_fromisoformat(text, ISOFORMAT_PYTHON_MINOR) {
        Ok(parsed) => parsed,
        Err(IsoError::InvalidString | IsoError::Message(_)) => return None,
    };
    if parsed.offset_micros.unwrap_or(0) == 0 {
        return None;
    }
    at_utc(&parsed).map(|utc| utc_isoformat(&utc))
}
