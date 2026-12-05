use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::graph::models::{JobSelection, ProjectGraph};
use crate::python_selection::main::attach_python_jobs_once::attach_python_jobs_once;
use crate::python_selection::models::{PythonSelectionGraph, SqlSelectionGraph};
use crate::python_selection::types::JobResolutions;

/// Attach jobs as publication resolves them, keeping each job's Python nodes as `(kind, name)` keys.
pub fn attach_python_jobs(
    sql: SqlSelectionGraph<'_>,
    python: &PythonSelectionGraph,
    catalog: BTreeMap<String, JobSelection>,
) -> ProjectGraph {
    attach_python_jobs_once(sql, python, catalog, &RefCell::new(JobResolutions::new()))
}
