//! An object's attribute as a flag, when it has one.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// Whether `name` of `value` is truthy; `false` when it is absent.
pub fn attribute_flag(value: &Bound<'_, PyAny>, name: &str) -> PyResult<bool> {
    match value.getattr_opt(name)? {
        Some(item) => item.is_truthy(),
        None => Ok(false),
    }
}
