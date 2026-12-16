//! The last cursor value an exclusive end bound includes.

use crate::cursor::_helpers::scalars::stepped;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_cursor::algebra::main::last_included::last_included;

/// One grain before an end on a grain boundary; one second before a time that falls inside a grain.
pub fn last_included_value<'py>(
    value: &Bound<'py, PyAny>,
    grain: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    stepped(value, grain, last_included)
}
