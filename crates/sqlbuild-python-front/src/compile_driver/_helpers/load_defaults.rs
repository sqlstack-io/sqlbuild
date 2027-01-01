//! The `[settings]` SQLBuild gives SQLLoad as the defaults of every source a build runs: `auto_widen` and `on_sub_millisecond`.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_load::loads::main::loader_source::loader_source;
use sqlbuild_load::loads::models::LoaderDeclaration;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlload::column_types::models::Warehouse;

/// The SQLLoad key that lets a column SQLLoad infers widen its table's type instead of failing the load.
const AUTO_WIDEN_KEY: &str = "auto_widen";
/// The SQLLoad key choosing what a timestamp finer than a millisecond does in an existing ClickHouse `DateTime64(3)` column.
const ON_SUB_MILLISECOND_KEY: &str = "on_sub_millisecond";
/// SQLLoad's own `on_sub_millisecond`, which SQLBuild leaves to it.
const SQLLOAD_SUB_MILLISECOND: &str = "fail";
/// Where a `@loader`'s Python source JSON holds its source settings.
const SOURCE_SETTINGS: &str = "settings";

/// The SQLLoad settings a compiled `project`'s `[settings]` make every source's default: `auto_widen = true` when it sets that, and `on_sub_millisecond` when it isn't SQLLoad's own default.
pub(crate) fn project_load_defaults(project: &Bound<'_, PyAny>) -> PyResult<toml::Table> {
    let settings: Bound<'_, PyAny> = native_field(project, "settings")?;
    let mut defaults = toml::Table::new();
    if native_field(&settings, AUTO_WIDEN_KEY)?.extract::<bool>()? {
        defaults.insert(AUTO_WIDEN_KEY.to_owned(), toml::Value::Boolean(true));
    }
    let sub_millisecond: String = native_field(&settings, ON_SUB_MILLISECOND_KEY)?.extract()?;
    if sub_millisecond != SQLLOAD_SUB_MILLISECOND {
        defaults.insert(
            ON_SUB_MILLISECOND_KEY.to_owned(),
            toml::Value::String(sub_millisecond),
        );
    }
    Ok(defaults)
}

/// `settings`, a source's or a sink entry's, given each of `defaults` they set none of their own of, which then wins.
pub(crate) fn with_load_defaults(mut settings: toml::Table, defaults: &toml::Table) -> toml::Table {
    for (key, value) in defaults {
        settings.entry(key.clone()).or_insert_with(|| value.clone());
    }
    settings
}

/// `declaration`'s Python source JSON for `warehouse`, its settings given each of `defaults` they set none of their own of.
pub(crate) fn loader_run_source(
    declaration: &LoaderDeclaration,
    (warehouse, defaults): (Warehouse, &toml::Table),
) -> PyResult<String> {
    let mut source: serde_json::Value = loader_source(declaration, warehouse)
        .map_err(|problem| PyValueError::new_err(problem.message))?;
    if let Some(settings) = source[SOURCE_SETTINGS].as_object_mut() {
        for (key, value) in defaults {
            let value = serde_json::to_value(value)
                .map_err(|error| PyValueError::new_err(error.to_string()))?;
            settings.entry(key.clone()).or_insert(value);
        }
    }
    Ok(source.to_string())
}
