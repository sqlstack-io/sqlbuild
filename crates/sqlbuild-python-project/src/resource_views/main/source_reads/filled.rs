//! Whether a `@loader` or a load fills the source an entry declares.

use crate::resource_views::_helpers::source_views::LOAD_FIELD;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Whether a `@loader` or a load fills the source `entry` declares.
pub fn filled(entry: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(!native_field(entry, "loader")?.is_none() || !native_field(entry, LOAD_FIELD)?.is_none())
}
