//! A Python `str` as JSON text; one holding a lone surrogate as UTF-16 code units.

use dagnet_core::json::models::JsonValue;
use pyo3::prelude::{Bound, PyResult};
use pyo3::types::{PyString, PyStringMethods};
use sqlbuild_python_base::boundary::main::utf16_units::utf16_units;

/// A Python `str` as JSON text; one holding a lone surrogate as UTF-16 code units.
pub(in crate::macro_bridge) fn text(value: &Bound<'_, PyString>) -> PyResult<JsonValue> {
    match value.to_str() {
        Ok(text) => Ok(JsonValue::String(text.to_owned())),
        Err(_) => utf16_units(value).map(JsonValue::Utf16),
    }
}
