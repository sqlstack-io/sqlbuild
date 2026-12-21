//! Raise when a DuckDB model, seed or source schema has the name of a database the connection sees.

use crate::compile_driver::_helpers::setup::duplicate_relations::written_resources;
use crate::compile_driver::_helpers::setup::targets::planner_error;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyStringMethods;
use sqlbuild_analysis::assembly::target_checks::constants::CATALOG_SCHEMA_CLASH_CODE;
use sqlbuild_analysis::assembly::target_checks::errors::TargetError;
use sqlbuild_analysis::assembly::target_checks::main::clashing_catalog::clashing_catalog;
use sqlbuild_analysis::assembly::target_checks::main::duckdb_catalogs::duckdb_catalogs;
use sqlbuild_analysis::assembly::target_checks::main::target_error_message::target_error_message;
use sqlbuild_analysis::assembly::target_checks::models::{
    AttachedDatabase, Catalog, CatalogSchemaClash,
};
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

/// The DuckDB adapter, whose connection names its database after its file.
const DUCKDB_ADAPTER: &str = "duckdb";
/// The MotherDuck adapter, whose connection names a MotherDuck database.
const MOTHERDUCK_ADAPTER: &str = "motherduck";

/// Raise for the first resource whose two-part names DuckDB could read as another database's.
pub(crate) fn catalog_schemas(
    adapter_name: &Bound<'_, PyAny>,
    project: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let motherduck: bool = match optional_text(adapter_name)?.as_deref() {
        Some(DUCKDB_ADAPTER) => false,
        Some(MOTHERDUCK_ADAPTER) => true,
        _ => return Ok(()),
    };
    let connection: Bound<'_, PyAny> = native_field(project, "effective_connection")?;
    let mut attached: Vec<AttachedDatabase> = Vec::new();
    let entries: Bound<'_, PyAny> = mapping_get(&connection, "attach")?;
    if !entries.is_none() {
        for entry in entries.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            attached.push(AttachedDatabase {
                alias: optional_text(&mapping_get(&entry, "alias")?)?,
                path: mapping_get(&entry, "path")?.str()?.to_cow()?.into_owned(),
                kind: optional_text(&mapping_get(&entry, "type")?)?,
            });
        }
    }
    let catalogs: Vec<Catalog> = duckdb_catalogs(
        motherduck,
        optional_text(&mapping_get(&connection, "database")?)?.as_deref(),
        &attached,
    );
    for (resource, destination) in written_resources(project)? {
        if optional_text(&native_field(&destination, "database")?)?.is_some() {
            continue;
        }
        let schema: Option<String> = optional_text(&native_field(&destination, "schema")?)?;
        clash(project, (resource, false), schema, &catalogs)?;
    }
    for source in native_field(project, "sources")?.try_iter()? {
        let entry: Bound<'_, PyAny> = native_field(&source?, "source_entry")?;
        if optional_text(&native_field(&entry, "database")?)?.is_some() {
            continue;
        }
        let resource: String = format!(
            "source '{}'",
            native_field(&entry, "name")?.str()?.to_cow()?
        );
        let schema: Option<String> = optional_text(&native_field(&entry, "schema")?)?;
        clash(project, (resource, true), schema, &catalogs)?;
    }
    Ok(())
}

/// Raise when `schema`, which `resource` writes or reads, has the name of one of `catalogs`.
fn clash(
    project: &Bound<'_, PyAny>,
    (resource, source): (String, bool),
    schema: Option<String>,
    catalogs: &[Catalog],
) -> PyResult<()> {
    let Some(schema) = schema else {
        return Ok(());
    };
    let Some(catalog) = clashing_catalog(&schema, catalogs) else {
        return Ok(());
    };
    Err(planner_error(
        project.py(),
        target_error_message(&TargetError::CatalogSchemaClash(CatalogSchemaClash {
            resource,
            schema,
            catalog: catalog.clone(),
            source,
        })),
        CATALOG_SCHEMA_CLASH_CODE,
        None,
    ))
}
