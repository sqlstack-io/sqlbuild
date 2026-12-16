//! `exclusive_end_override`: the exclusive bound an operator's end cursor names.

use crate::algebra::_helpers::arithmetic::shift_bound;
use crate::algebra::constants::TEMPORAL_BOUNDS_NEED_GRAIN;
use crate::algebra::errors::CursorError;
use crate::algebra::models::{Grain, Scalar, ScalarValue};

/// Where an end cursor stops: a date includes its whole day, so it ends at the next day's start; a time is the cutoff itself; an integer includes its value.
pub fn exclusive_end_override(value: &Scalar) -> Result<Scalar, CursorError> {
    match value.value {
        ScalarValue::Timestamp(_) => Ok(value.clone()),
        ScalarValue::Date(_) | ScalarValue::Integer(_) => {
            shift_bound(value, Some(Grain::Day), 1, TEMPORAL_BOUNDS_NEED_GRAIN)
        }
    }
}
