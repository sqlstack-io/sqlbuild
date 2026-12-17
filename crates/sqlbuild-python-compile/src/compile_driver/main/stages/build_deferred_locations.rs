//! Build physical locations for all models and seeds under a deferred target.

use crate::compile_driver::_helpers::stages::deferral::DeferredNaming;
use crate::compile_driver::_helpers::stages::deferral::deferred_locations;
use pyo3::prelude::PyAny;
use pyo3::prelude::{Bound, PyResult};
use pyo3::types::PyDict;
use sqlbuild_python_base::python_entry;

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
pub fn build_deferred_locations<'py>(
    project: &Bound<'py, PyAny>,
    (deferred_target_config, effective_vars): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (default_schema, default_database): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    render_qualified_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    deferred_locations(
        project,
        &DeferredNaming {
            target_config: deferred_target_config.clone(),
            effective_vars: effective_vars.clone(),
            default_schema: default_schema.clone(),
            default_database: default_database.clone(),
            render_qualified_name: render_qualified_name.clone(),
        },
    )
}
