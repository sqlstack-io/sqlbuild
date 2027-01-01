//! The `CompiledRelationLocation` of a destination.

use crate::compiled_views::models::CompiledViewClasses;
use pyo3::prelude::{Py, PyAny, PyAnyMethods, PyResult};
use sqlbuild_project::models::DestinationFact;

/// The `CompiledRelationLocation` of a destination.
pub fn relation_location(
    classes: &CompiledViewClasses<'_>,
    destination: &DestinationFact,
) -> PyResult<Py<PyAny>> {
    Ok(classes
        .relation_location
        .call1((
            &destination.database,
            &destination.schema,
            &destination.name,
            &destination.qualified_name,
            &destination.logical_schema,
            &destination.logical_database,
        ))?
        .unbind())
}
