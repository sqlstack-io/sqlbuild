//! The SQL keys and Python nodes selectors name over the project graph, with the audits and past runs they name attached.

use crate::graph::_helpers::python_nodes::python_selection::resolve_over;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_analysis::python_selection::models::RunSelection;

/// The SQL keys, audits included, and Python node names, checks included, that `select` minus `exclude` name over `project_graph` and `python_graph`, as build resolves them.
pub fn python_sql_nodes(
    project_graph: &Bound<'_, PyAny>,
    python_graph: &Bound<'_, PyAny>,
    (select, exclude): (&[String], &[String]),
) -> PyResult<RunSelection> {
    resolve_over(project_graph, python_graph, (select, exclude), true)
}
