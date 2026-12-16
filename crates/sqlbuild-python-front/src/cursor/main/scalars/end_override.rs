//! The exclusive bound an operator's end cursor names.

use crate::cursor::_helpers::scalars::stepped;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::pyfunction;
use sqlbuild_cursor::algebra::main::exclusive_end_override::exclusive_end_override;

/// Where an end cursor stops: the next day's start for a date, the time itself, or one past an integer.
#[pyfunction(name = "cursor_exclusive_end_override")]
#[pyo3(signature = (*, value))]
pub fn end_override<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    stepped(
        value,
        &value.py().None().into_bound(value.py()),
        |scalar, _| exclusive_end_override(scalar),
    )
}
