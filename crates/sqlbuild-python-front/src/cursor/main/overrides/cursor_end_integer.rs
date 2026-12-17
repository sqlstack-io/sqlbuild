//! An end integer override as the exclusive `int` it stops at: one past the value, which is included.

use crate::cursor::_helpers::scalars::parse_integer;
use crate::cursor::main::overrides::cursor_integer::cursor_integer;
use crate::cursor::main::scalars::end_override::end_override;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// An end integer override as the exclusive `int` it stops at: one past the value, which is included.
pub fn cursor_end_integer<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let integer: Bound<'py, PyAny> = cursor_integer(value)?;
    if integer.is_none() {
        return Ok(integer);
    }
    cursor_integer(&end_override(&parse_integer(&integer)?)?)
}
