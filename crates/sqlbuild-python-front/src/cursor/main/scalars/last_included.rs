//! The last cursor value an exclusive end bound includes.

use crate::cursor::_helpers::scalars::stepped;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_cursor::algebra::main::exclusive_to_inclusive::exclusive_to_inclusive;
use sqlbuild_cursor::algebra::main::floor_to_grain::floor_to_grain;
use sqlbuild_cursor::algebra::models::{Grain, ScalarValue};

/// One grain before an end on a grain boundary; one second before a time that falls inside a grain.
pub fn last_included_value<'py>(
    value: &Bound<'py, PyAny>,
    grain: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    stepped(value, grain, |scalar, grain| {
        let step: Option<Grain> = match (&scalar.value, &floor_to_grain(scalar, grain).value) {
            (ScalarValue::Timestamp(end), ScalarValue::Timestamp(floor))
                if end.local != floor.local =>
            {
                Some(Grain::Second)
            }
            _ => grain,
        };
        exclusive_to_inclusive(scalar, step)
    })
}
