//! Gather existing relations from the deferred target's relation-location schemas.

use crate::compile_driver::_helpers::stages::deferral::deferred_relations;
use pyo3::prelude::PyAny;
use pyo3::prelude::{Bound, PyResult};
use pyo3::types::PyDict;
use sqlbuild_python_base::python_entry;

/// Gather existing relations from the deferred target's relation-location schemas.
#[python_entry("gather_deferred_relations", keywords = (&["adapter", "connection", "deferred_locations"], &[]))]
pub fn gather_deferred_relations<'py>(
    adapter: &Bound<'py, PyAny>,
    connection: &Bound<'py, PyAny>,
    deferred_locations: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    deferred_relations(adapter, connection, deferred_locations)
}
