//! `raised_exception`: a user's Python exception read as its class, message and place.

use std::path::Path;

use pyo3::exceptions::PyBaseException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyTypeMethods;
use sqlbuild_core::node_failures::models::RaisedException;

use crate::native_host::main::raised_message::raised_message;

/// `error`'s class name, its message and, when it has a traceback, where it was raised.
pub fn raised_exception(error: &Bound<'_, PyBaseException>) -> PyResult<RaisedException> {
    Ok(RaisedException {
        type_name: error.get_type().name()?.to_string(),
        message: raised_message(error.as_any())?,
        place: raised_place(error)?,
    })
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
