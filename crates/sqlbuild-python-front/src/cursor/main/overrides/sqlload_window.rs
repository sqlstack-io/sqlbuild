//! A run's cursor window as SQLLoad's typed flags, bounded as the build bounds its own loads.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::cursor::main::overrides::cursor_end_integer::cursor_end_integer;
use crate::cursor::main::overrides::cursor_end_timestamp::cursor_end_timestamp;
use crate::cursor::main::overrides::cursor_integer::cursor_integer;
use crate::cursor::main::overrides::cursor_timestamp::cursor_timestamp;
use crate::cursor::types::SqlloadWindow;

/// `overrides` (a typed `CursorOverrides`, or `None`) as SQLLoad's typed flags, the start and end timestamps then the start and end integers, each as text and the end one past the last value it includes, as the build hands its loads the window.
pub fn sqlload_window(overrides: &Bound<'_, PyAny>) -> PyResult<SqlloadWindow> {
    if overrides.is_none() {
        return Ok(((None, None), (None, None)));
    }
    let text = |value: Bound<'_, PyAny>| -> PyResult<Option<String>> {
        match value.is_none() {
            true => Ok(None),
            false => Ok(Some(value.str()?.extract()?)),
        }
    };
    Ok((
        (
            text(cursor_timestamp(&native_field(overrides, "start_ts")?)?)?,
            text(cursor_end_timestamp(&native_field(overrides, "end_ts")?)?)?,
        ),
        (
            text(cursor_integer(&native_field(overrides, "start_int")?)?)?,
            text(cursor_end_integer(&native_field(overrides, "end_int")?)?)?,
        ),
    ))
}
