//! A run's cursor window as SQLLoad's typed flags, bounded as the build bounds its own loads.

use chrono::NaiveDateTime;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::cursor::main::overrides::cursor_end_integer::cursor_end_integer;
use crate::cursor::main::overrides::cursor_end_timestamp::cursor_end_timestamp;
use crate::cursor::main::overrides::cursor_integer::cursor_integer;
use crate::cursor::main::overrides::cursor_timestamp::cursor_timestamp;
use crate::cursor::types::SqlloadWindow;

/// `overrides` (a typed `CursorOverrides`, or `None`) as SQLLoad's typed flags, the start and end timestamps then the start and end integers, timestamps as RFC 3339 text (a naive one in UTC), each end one past the last value it includes, as the build hands its loads the window.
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
    let stamp = |value: Bound<'_, PyAny>| -> PyResult<Option<String>> {
        Ok(text(value)?.map(|text| rfc3339(&text)))
    };
    Ok((
        (
            stamp(cursor_timestamp(&native_field(overrides, "start_ts")?)?)?,
            stamp(cursor_end_timestamp(&native_field(overrides, "end_ts")?)?)?,
        ),
        (
            text(cursor_integer(&native_field(overrides, "start_int")?)?)?,
            text(cursor_end_integer(&native_field(overrides, "end_int")?)?)?,
        ),
    ))
}

/// A Python `datetime`'s text as the RFC 3339 SQLLoad reads: a naive one in UTC, as the build reads it.
fn rfc3339(text: &str) -> String {
    match NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f") {
        Ok(naive) => naive.and_utc().to_rfc3339(),
        Err(_) => text.replacen(' ', "T", 1),
    }
}
