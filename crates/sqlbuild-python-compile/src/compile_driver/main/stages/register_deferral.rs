//! Register the deferral functions and classes.

use crate::compile_driver::main::stages::build_deferred_locations::build_deferred_locations;
use crate::compile_driver::main::stages::gather_deferred_relations::gather_deferred_relations;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Gather existing relations from the deferred target's relation-location schemas.
#[pyo3::pyfunction]
#[pyo3(name = "gather_deferred_relations", signature = (**options))]
fn gather_deferred_relations_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "gather_deferred_relations",
            options,
            (&["adapter", "connection", "deferred_locations"], &[]),
        )?;
    gather_deferred_relations(
        &arguments.value("adapter")?,
        &arguments.value("connection")?,
        &arguments.value("deferred_locations")?,
    )
}

/// Build physical locations for all models and seeds under a deferred target.
#[pyo3::pyfunction]
#[pyo3(name = "build_deferred_locations", signature = (**options))]
fn build_deferred_locations_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "build_deferred_locations",
            options,
            (
                &[
                    "project",
                    "deferred_target_config",
                    "effective_vars",
                    "default_schema",
                    "default_database",
                    "render_qualified_name",
                ],
                &[],
            ),
        )?;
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

/// Register the deferral functions and classes.
pub fn register_deferral(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(build_deferred_locations_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(
        gather_deferred_relations_keywords,
        module
    )?)
}
