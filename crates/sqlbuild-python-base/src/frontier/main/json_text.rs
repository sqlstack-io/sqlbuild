//! A Python `str` as JSON text; one holding a lone surrogate as UTF-16 code units.

use dagnet_core::json::models::JsonValue;
use dagnet_python::bindings::main::utf16_units::utf16_units;
use pyo3::prelude::{Bound, PyResult};
use pyo3::types::{PyString, PyStringMethods};

/// A Python `str` as JSON text; one holding a lone surrogate as UTF-16 code units.
pub fn json_text(value: &Bound<'_, PyString>) -> PyResult<JsonValue> {
    match value.to_str() {
        Ok(text) => Ok(JsonValue::String(text.to_owned())),
        Err(_) => utf16_units(value).map(JsonValue::Utf16),
    }
}
