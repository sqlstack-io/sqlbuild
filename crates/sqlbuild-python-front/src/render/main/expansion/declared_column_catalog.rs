//! Declared column catalog.

use crate::render::_helpers::expansion::declared_columns::catalog;
use crate::render::models::DeclaredColumnCatalog;
use pyo3::prelude::{Bound, Py, PyAny, PyResult};
use sqlbuild_python_base::records::models::NativeRecord;

/// The `ctx.columns` catalog over `discovered`, the project's discovered inputs.
pub fn declared_column_catalog(
    discovered: &Bound<'_, PyAny>,
) -> PyResult<Py<DeclaredColumnCatalog>> {
    let record: Py<NativeRecord> = discovered.cast::<NativeRecord>()?.clone().unbind();
    Py::new(discovered.py(), catalog(record))
}
