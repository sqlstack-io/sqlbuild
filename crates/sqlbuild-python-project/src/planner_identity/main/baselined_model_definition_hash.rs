//! A model query's definition hash as a build compares it with `recorded`, for code outside the planner.

use crate::planner_identity::main::baselined_model_query_hash::baselined_model_query_hash;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;

/// The model query's definition hash, kept at `recorded`'s while the recorded SQL still fingerprints the same.
#[pyfunction]
#[pyo3(signature = (*, model_name, query_sql, dialect, recorded))]
pub fn baselined_model_definition_hash(
    py: Python<'_>,
    model_name: &str,
    query_sql: &str,
    dialect: Option<&str>,
    recorded: &Bound<'_, PyAny>,
) -> PyResult<String> {
    baselined_model_query_hash(py, model_name, (query_sql, dialect), recorded)
}
