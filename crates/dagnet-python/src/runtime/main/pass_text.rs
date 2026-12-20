//! A Python `str` as `surrogatepass` UTF-8 bytes.

use crate::runtime::constants::{SURROGATE_PASS, UTF8};
use dagnet_core::command_output::types::PassText;
use pyo3::prelude::{Bound, PyAnyMethods, PyResult};
use pyo3::types::{PyBytes, PyBytesMethods, PyString, PyStringMethods};

/// A Python `str` as `surrogatepass` UTF-8 bytes.
pub fn pass_text(value: &Bound<'_, PyString>) -> PyResult<PassText> {
    if let Ok(text) = value.to_str() {
        return Ok(text.as_bytes().to_vec());
    }
    Ok(value
        .call_method1("encode", (UTF8, SURROGATE_PASS))?
        .cast_into::<PyBytes>()?
        .as_bytes()
        .to_vec())
}
