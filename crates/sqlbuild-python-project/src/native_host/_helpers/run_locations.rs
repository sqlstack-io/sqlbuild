//! The schemas a build or seed writes, where it records its rows in the runs table, each once.

use crate::native_host::constants::SKIP_ACTION;
use crate::native_host::main::target_location::target_location;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::analysis_route::main::same_unquoted_name::same_unquoted_name;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::native_host::models::Location;
use sqlbuild_state::runs::constants::SEED_COMMAND;
use sqlbuild_state::runs::main::distinct_run_schemas::distinct_run_schemas;
use sqlbuild_state::runs::models::RunSchema;
use std::collections::BTreeSet;

/// The schema of a relation the run writes; None for a relation without one.
fn written_schema(destination: &Bound<'_, PyAny>) -> PyResult<Option<Location>> {
    let schema: Option<String> = native_field(destination, "schema")?.extract()?;
    schema
        .map(|schema| {
            Ok(Location {
                database: native_field(destination, "database")?.extract()?,
                schema,
            })
        })
        .transpose()
}

/// Each physical schema of `schemas` once, as the dialect resolves names; else SQLBuild's own-tables location.
fn run_locations(
    schemas: BTreeSet<Location>,
    (own_tables, project): (Option<Location>, &Bound<'_, PyAny>),
) -> PyResult<Vec<Location>> {
    if schemas.is_empty() {
        return Ok(own_tables.into_iter().collect());
    }
    let dialect: Option<String> = native_field(project, "sql_analysis_dialect")?.extract()?;
    let target_database: Option<String> = target_location(project, "effective_target_database")?;
    let same_name = |left: &str, right: &str| same_unquoted_name(dialect.as_deref(), left, right);
    Ok(distinct_run_schemas(
        schemas
            .into_iter()
            .map(|location| RunSchema {
                database: location.database,
                schema: location.schema,
            })
            .collect(),
        target_database.as_deref(),
        &same_name,
    )
    .into_iter()
    .map(|schema| Location {
        database: schema.database,
        schema: schema.schema,
    })
    .collect())
}

/// The schemas `command`'s plan writes: `sqb seed`'s seeds'; a build's models' and seeds' that run, its functions', its sources' unless a `loader_connection` owns them.
pub(crate) fn written_schemas(
    command: &str,
    (plan, loader_owns_sources): (&Bound<'_, PyAny>, bool),
) -> PyResult<BTreeSet<Location>> {
    if command == SEED_COMMAND {
        return native_field(plan, "seed_entries")?
            .try_iter()?
            .map(|entry| written_schema(&native_field(&entry?, "destination")?))
            .filter_map(Result::transpose)
            .collect();
    }
    let mut schemas: BTreeSet<Location> = BTreeSet::new();
    for entries in ["model_entries", "seed_entries"] {
        for entry in native_field(plan, entries)?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            if !native_field(&entry, "action")?.eq(SKIP_ACTION)? {
                schemas.extend(written_schema(&native_field(&entry, "destination")?)?);
            }
        }
    }
    for entry in native_field(plan, "function_entries")?.try_iter()? {
        schemas.extend(written_schema(&native_field(&entry?, "destination")?)?);
    }
    if loader_owns_sources {
        return Ok(schemas);
    }
    let sources: Bound<'_, PyAny> = native_field(plan, "source_map")?;
    for entry in native_field(plan, "source_load_entries")?.try_iter()? {
        if let Some(source) = sources
            .call_method1("get", (native_field(&entry?, "name")?,))?
            .extract::<Option<Bound<'_, PyAny>>>()?
        {
            schemas.extend(written_schema(&source)?);
        }
    }
    Ok(schemas)
}

/// Where `command` records: the schemas it writes, else SQLBuild's own-tables location.
pub(crate) fn write_locations(
    command: &str,
    (pipeline, loader_owns_sources): (&Bound<'_, PyAny>, bool),
    own_tables: Option<Location>,
) -> PyResult<Vec<Location>> {
    let schemas = written_schemas(
        command,
        (&native_field(pipeline, "plan_output")?, loader_owns_sources),
    )?;
    run_locations(schemas, (own_tables, &native_field(pipeline, "project")?))
}
