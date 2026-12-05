//! A Python exception read as the class, message and place a failure record needs.

use std::path::Path;

use pyo3::exceptions::PyBaseException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyTypeMethods;
use sqlbuild_core::node_failures::models::RaisedError;

/// `error`'s class name, its message and, when it has a traceback, where it was raised.
pub(crate) fn raised_error(error: &Bound<'_, PyBaseException>) -> PyResult<RaisedError> {
    Ok(RaisedError {
        type_name: error.get_type().name()?.to_string(),
        message: raised_message(error)?,
        place: raised_place(error)?,
    })
}

/// A coded error's own `message` attribute, as `error_message` reads it, else `str(error)`.
fn raised_message(error: &Bound<'_, PyBaseException>) -> PyResult<String> {
    match error.getattr_opt("message")? {
        Some(message) => Ok(message.str()?.to_string()),
        None => Ok(error.str()?.to_string()),
    }
}

/// The innermost traceback frame as `File "loader.py", line 6, in raw_events`.
fn raised_place(error: &Bound<'_, PyBaseException>) -> PyResult<Option<String>> {
    let mut frame: Bound<'_, PyAny> = error.getattr("__traceback__")?;
    if frame.is_none() {
        return Ok(None);
    }
    loop {
        let next: Bound<'_, PyAny> = frame.getattr("tb_next")?;
        if next.is_none() {
            break;
        }
        frame = next;
    }
    let code: Bound<'_, PyAny> = frame.getattr("tb_frame")?.getattr("f_code")?;
    let filename: String = code.getattr("co_filename")?.extract()?;
    let file: &str = Path::new(&filename)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&filename);
    let line: i64 = frame.getattr("tb_lineno")?.extract()?;
    let function: String = code.getattr("co_name")?.extract()?;
    Ok(Some(format!("File \"{file}\", line {line}, in {function}")))
}
