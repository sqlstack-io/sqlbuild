//! `--select` minus `--exclude` for a command whose run selectors read past runs, such as `sqb freshness failed:<run>`.

use crate::planner_selection::_helpers::selectors::resolved_with_runs;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyFrozenSet;
use sqlbuild_analysis::graph::models::ProjectGraph;

/// `--select` minus `--exclude` on `project`'s `graph`, where run selectors read the past runs the command reads, less the audits they ran, and `audit:` is refused; adds the functions selected models need.
pub fn select_with_past_runs<'py>(
    project: &Bound<'py, PyAny>,
    graph: &ProjectGraph,
    (select, exclude): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyFrozenSet>> {
    resolved_with_runs(project, graph, (select, exclude))
}
