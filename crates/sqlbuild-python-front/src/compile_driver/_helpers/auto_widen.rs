//! `[settings] auto_widen`, which SQLBuild gives SQLLoad as the default of every source a build runs.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_load::loads::main::loader_source::loader_source;
use sqlbuild_load::loads::models::LoaderDeclaration;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlload::column_types::models::Warehouse;

/// The SQLLoad key that lets a column SQLLoad infers widen its table's type instead of failing the load.
const AUTO_WIDEN_KEY: &str = "auto_widen";
/// Where a `@loader`'s Python source JSON holds its source settings.
const SOURCE_SETTINGS: &str = "settings";

/// `[settings] auto_widen` of a compiled `project`.
pub(crate) fn project_auto_widen(project: &Bound<'_, PyAny>) -> PyResult<bool> {
    native_field(&native_field(project, "settings")?, AUTO_WIDEN_KEY)?.extract()
}

/// `settings`, a source's or a sink entry's, given `auto_widen = true` when the project `widen`s and they set none of their own, which then wins.
pub(crate) fn widen_by_default(mut settings: toml::Table, widen: bool) -> toml::Table {
    if widen {
        settings
            .entry(AUTO_WIDEN_KEY)
            .or_insert(toml::Value::Boolean(true));
    }
    settings
}

/// `declaration`'s Python source JSON for `warehouse`, its settings given `auto_widen = true` when the project `widen`s and they set none of their own.
pub(crate) fn loader_run_source(
    declaration: &LoaderDeclaration,
    (warehouse, widen): (Warehouse, bool),
) -> PyResult<String> {
    let mut source: serde_json::Value = loader_source(declaration, warehouse)
        .map_err(|problem| PyValueError::new_err(problem.message))?;
    if let (true, Some(settings)) = (widen, source[SOURCE_SETTINGS].as_object_mut()) {
        settings
            .entry(AUTO_WIDEN_KEY)
            .or_insert(serde_json::Value::Bool(true));
    }
    Ok(source.to_string())
}
