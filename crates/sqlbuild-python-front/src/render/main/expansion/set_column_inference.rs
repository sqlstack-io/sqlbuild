//! Set whether `ctx.columns(ref=...)` reads fall back to inferred columns in this compile.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::render::_helpers::expansion::declared_columns::COLUMN_CATALOG_FIELD;
use crate::render::models::{ColumnInference, DeclaredColumnCatalog};

/// Set `macro_context`'s column catalog to `inference`; a context without a catalog is left alone.
pub fn set_column_inference(
    macro_context: &Bound<'_, PyAny>,
    inference: ColumnInference,
) -> PyResult<()> {
    let catalog: Bound<'_, PyAny> = native_field(macro_context, COLUMN_CATALOG_FIELD)?;
    if catalog.is_none() {
        return Ok(());
    }
    let catalog: Bound<'_, DeclaredColumnCatalog> = catalog.cast_into()?;
    *catalog
        .get()
        .inference
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = inference;
    Ok(())
}
