//! `surrogatepass` UTF-8 bytes as a Python `str`.

use crate::runtime::constants::{SURROGATE_PASS, UTF8};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyBytes, PyString};

/// `surrogatepass` UTF-8 bytes as a Python `str`.
pub fn python_text<'py>(py: Python<'py>, value: &[u8]) -> PyResult<Bound<'py, PyAny>> {
    match std::str::from_utf8(value) {
        Ok(text) => Ok(PyString::new(py, text).into_any()),
        Err(_) => PyBytes::new(py, value).call_method1("decode", (UTF8, SURROGATE_PASS)),
    }
}
