//! Take the model whose inferred columns the current render waits for.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::render::_helpers::expansion::declared_columns::COLUMN_CATALOG_FIELD;
use crate::render::models::DeclaredColumnCatalog;

/// Take the model `macro_context`'s current render waits for, clearing it.
pub fn take_pending_columns(macro_context: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let catalog: Bound<'_, PyAny> = native_field(macro_context, COLUMN_CATALOG_FIELD)?;
    if catalog.is_none() {
        return Ok(None);
    }
    let catalog: Bound<'_, DeclaredColumnCatalog> = catalog.cast_into()?;
    Ok(catalog
        .get()
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take())
}
