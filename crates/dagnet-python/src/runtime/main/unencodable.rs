//! The `UnicodeEncodeError` Python raises encoding `text` with a lone surrogate.

use crate::runtime::constants::UTF8;
use crate::runtime::main::python_text::python_text;
use dagnet_core::command_output::errors::UnencodableText;
use pyo3::exceptions::PyUnicodeEncodeError;
use pyo3::prelude::{PyAnyMethods, PyErr, Python};

/// The `UnicodeEncodeError` Python raises encoding `text` with a lone surrogate.
pub fn unencodable(py: Python<'_>, text: &[u8], error: &UnencodableText) -> PyErr {
    let raised = python_text(py, text).and_then(|text| {
        py.get_type::<PyUnicodeEncodeError>().call1((
            UTF8,
            text,
            error.position,
            error.position + 1,
            "surrogates not allowed",
        ))
    });
    match raised {
        Ok(exception) => PyErr::from_value(exception),
        Err(failure) => failure,
    }
}
