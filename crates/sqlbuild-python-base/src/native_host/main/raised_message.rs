//! `raised_message`: the message a raised Python exception states.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;

/// A coded error's own non-empty `message` string, else `str(error)`.
pub fn raised_message(error: &Bound<'_, PyAny>) -> PyResult<String> {
    match error
        .getattr_opt("message")?
        .filter(|message| message.is_instance_of::<PyString>())
    {
        Some(message) if message.is_truthy()? => Ok(message.str()?.to_string()),
        _ => Ok(error.str()?.to_string()),
    }
}
