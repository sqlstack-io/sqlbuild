//! Raise when a DuckDB schema has the name of a database the connection sees.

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
    AttachedDatabase, Catalog, CatalogOrigin, CatalogSchemaClash,
};
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

/// The DuckDB adapter, whose connection names its database after its file.
const DUCKDB_ADAPTER: &str = "duckdb";
/// The MotherDuck adapter, whose connection names a MotherDuck database.
const MOTHERDUCK_ADAPTER: &str = "motherduck";

/// A model or seed as messages name it, with the database and schema it writes.
type WrittenSchema = (String, Option<String>, String);

/// Raise for a model, seed, or source that reads a written schema, whose two-part names DuckDB could misread.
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
    let own_catalog: Option<String> = catalogs
        .first()
        .filter(|catalog| {
            !matches!(
                catalog.origin,
                CatalogOrigin::Attached | CatalogOrigin::Builtin
            )
        })
        .map(|catalog| catalog.name.to_lowercase());
    let mut written: Vec<WrittenSchema> = Vec::new();
    for (resource, destination) in written_resources(project)? {
        if let Some(schema) = optional_text(&native_field(&destination, "schema")?)? {
            let database: Option<String> =
                optional_text(&native_field(&destination, "database")?)?;
            written.push((resource, database, schema));
        }
    }
    for source in native_field(project, "sources")?.try_iter()? {
        let entry: Bound<'_, PyAny> = native_field(&source?, "source_entry")?;
        if optional_text(&native_field(&entry, "database")?)?.is_some() {
            continue;
        }
        let Some(schema) = optional_text(&native_field(&entry, "schema")?)? else {
            continue;
        };
        let writer: Option<&String> = written.iter().find_map(|(resource, database, written)| {
            let own: bool = database
                .as_ref()
                .is_none_or(|database| Some(database.to_lowercase()) == own_catalog);
            (own && written.to_lowercase() == schema.to_lowercase()).then_some(resource)
        });
        if let Some(writer) = writer {
            let resource: String = format!(
                "source '{}'",
                native_field(&entry, "name")?.str()?.to_cow()?
            );
            clash(project, (resource, Some(writer.clone())), schema, &catalogs)?;
        }
    }
    for (resource, database, schema) in written {
        if database.is_none() {
            clash(project, (resource, None), schema, &catalogs)?;
        }
    }
    Ok(())
}

/// Raise when `schema` of `resource`, written by `writer` for a source, has a name in `catalogs`.
fn clash(
    project: &Bound<'_, PyAny>,
    (resource, writer): (String, Option<String>),
    schema: String,
    catalogs: &[Catalog],
) -> PyResult<()> {
    let Some(catalog) = clashing_catalog(&schema, catalogs) else {
        return Ok(());
    };
    Err(planner_error(
        project.py(),
        target_error_message(&TargetError::CatalogSchemaClash(CatalogSchemaClash {
            resource,
            schema,
            catalog: catalog.clone(),
            writer,
        })),
        CATALOG_SCHEMA_CLASH_CODE,
        None,
    ))
}
