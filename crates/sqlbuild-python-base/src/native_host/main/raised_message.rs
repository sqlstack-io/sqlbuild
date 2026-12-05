//! `raised_message`: the message a raised Python exception states.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// A coded error's own `message` attribute, else `str(error)`.
pub fn raised_message(error: &Bound<'_, PyAny>) -> PyResult<String> {
    match error.getattr_opt("message")? {
        Some(message) => Ok(message.str()?.to_string()),
        None => Ok(error.str()?.to_string()),
    }
}
