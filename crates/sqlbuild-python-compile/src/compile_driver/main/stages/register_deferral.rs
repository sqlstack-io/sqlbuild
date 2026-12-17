//! Register the deferral functions and classes.

use crate::compile_driver::main::stages::build_deferred_locations::build_deferred_locations;
use crate::compile_driver::main::stages::gather_deferred_relations::gather_deferred_relations;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Gather existing relations from the deferred target's relation-location schemas.
#[python_entry("gather_deferred_relations", keywords = (&["adapter", "connection", "deferred_locations"], &[]))]
fn gather_deferred_relations_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    gather_deferred_relations(
        &arguments.value("adapter")?,
        &arguments.value("connection")?,
        &arguments.value("deferred_locations")?,
    )
}

const BUILD_DEFERRED_LOCATIONS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "project",
        "deferred_target_config",
        "effective_vars",
        "default_schema",
        "default_database",
        "render_qualified_name",
    ],
    &[],
);

/// Build physical locations for all models and seeds under a deferred target.
#[python_entry("build_deferred_locations", keywords = BUILD_DEFERRED_LOCATIONS_OPTIONS)]
fn build_deferred_locations_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    build_deferred_locations(
        &arguments.value("project")?,
        (
            &arguments.value("deferred_target_config")?,
            &arguments.value("effective_vars")?,
        ),
        (
            &arguments.value("default_schema")?,
            &arguments.value("default_database")?,
        ),
        &arguments.value("render_qualified_name")?,
    )
}
