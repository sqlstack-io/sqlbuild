//! Undeclared source columns.

use crate::planner_resolution::_helpers::references::drift::selected_readers;
use crate::planner_resolution::_helpers::references::sources::enforced_undeclared_columns;
use crate::planner_resolution::models::ContractViolation;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::native_host::models::Dialect;
use std::collections::BTreeSet;

/// The `S406` warning of each enforced source a selected model reads whose warehouse table has
/// columns its declaration lacks.
pub fn undeclared_source_columns<'py>(
    project: &Bound<'py, PyAny>,
    lookups: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    dialect: &Bound<'py, Dialect>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<Vec<ContractViolation>> {
    let undeclared = enforced_undeclared_columns(lookups, dialect)?;
    if undeclared.is_empty() {
        return Ok(Vec::new());
    }
    let read: BTreeSet<String> = selected_readers(project, selected_keys)?
        .into_iter()
        .flat_map(|reader| reader.sources)
        .collect();
    Ok(undeclared
        .into_iter()
        .filter(|(name, _)| read.contains(name))
        .map(|(_, warning)| warning)
        .collect())
}
