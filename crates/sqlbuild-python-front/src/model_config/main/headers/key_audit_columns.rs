//! The key columns one audit names, as Rules' declared keys read them.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;
use sqlbuild_model_config::header_metadata::constants::{NOT_NULL_AUDIT_NAME, UNIQUE_AUDIT_NAME};

/// A built-in `unique`'s `columns` list, or the text `column` of a `unique` or `not_null`; else empty.
pub fn key_audit_columns(
    definition: &str,
    (columns, column): (Option<Bound<'_, PyAny>>, Option<Bound<'_, PyAny>>),
) -> PyResult<Vec<String>> {
    let keyed: bool = definition == UNIQUE_AUDIT_NAME || definition == NOT_NULL_AUDIT_NAME;
    match (columns, column) {
        (Some(list), _) if definition == UNIQUE_AUDIT_NAME => list.extract(),
        (_, Some(text)) if keyed && text.is_instance_of::<PyString>() => Ok(vec![text.extract()?]),
        _ => Ok(Vec::new()),
    }
}
