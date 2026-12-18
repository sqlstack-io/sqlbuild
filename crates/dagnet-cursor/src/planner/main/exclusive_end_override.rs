//! `exclusive_end_override`: the exclusive bound an operator's end cursor names.

use crate::algebra::errors::CursorError;
use crate::algebra::main::inclusive_to_exclusive::inclusive_to_exclusive;
use crate::algebra::models::{Grain, Scalar, ScalarValue};

/// Where an end cursor stops: a date includes its whole day, so it ends at the next day's start; a time is the cutoff itself; an integer includes its value.
pub fn exclusive_end_override(value: &Scalar) -> Result<Scalar, CursorError> {
    match value.value {
        ScalarValue::Timestamp(_) => Ok(value.clone()),
        ScalarValue::Date(_) | ScalarValue::Integer(_) => {
            inclusive_to_exclusive(value, Some(Grain::Day))
        }
    }
}
