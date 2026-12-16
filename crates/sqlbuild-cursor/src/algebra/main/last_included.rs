//! `last_included`: the last cursor value an exclusive end bound includes.

use crate::algebra::_helpers::arithmetic::{floor_scalar, shift_bound};
use crate::algebra::constants::TEMPORAL_BOUNDS_NEED_GRAIN;
use crate::algebra::errors::CursorError;
use crate::algebra::models::{Grain, Scalar, ScalarValue};

/// One grain before an end on a grain boundary; one second before a time that falls inside a grain.
pub fn last_included(value: &Scalar, grain: Option<Grain>) -> Result<Scalar, CursorError> {
    let step: Option<Grain> = match (&value.value, &floor_scalar(value, grain).value) {
        (ScalarValue::Timestamp(end), ScalarValue::Timestamp(floor))
            if end.local != floor.local =>
        {
            Some(Grain::Second)
        }
        _ => grain,
    };
    shift_bound(value, step, -1, TEMPORAL_BOUNDS_NEED_GRAIN)
}
