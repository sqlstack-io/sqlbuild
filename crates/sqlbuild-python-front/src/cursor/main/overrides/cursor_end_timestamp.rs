//! An end timestamp override as the exclusive `datetime` it stops at: a date ends at the next day's start.

use crate::cursor::main::overrides::cursor_timestamp::cursor_timestamp;
use crate::cursor::main::scalars::end_override::end_override;
use crate::cursor::main::scalars::parse_value::parse_value;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;

/// An end timestamp override as the exclusive `datetime` it stops at: a date ends at the next day's start, a time at itself.
pub fn cursor_end_timestamp<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if value.is_none() {
        return Ok(value.clone());
    }
    let parsed: Bound<'py, PyAny> = if value.is_instance_of::<PyString>() {
        parse_value(value, &PyString::new(value.py(), "timestamp").into_any())?
    } else {
        value.clone()
    };
    cursor_timestamp(&end_override(&parsed)?)
}
