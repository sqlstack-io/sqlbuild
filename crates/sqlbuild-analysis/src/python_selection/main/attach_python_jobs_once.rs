//! Attach jobs to a graph, resolving each job selection once across the graphs that share a memo of them.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::assembly::project::types::ObjectKey;
use crate::graph::main::attach_jobs_with::attach_jobs_with;
use crate::graph::models::{JobSelection, ProjectGraph};
use crate::python_selection::_helpers::nodes::job_keys;
use crate::python_selection::_helpers::unified::run_selection;
use crate::python_selection::models::{PythonSelectionGraph, SelectionContext, SqlSelectionGraph};
use crate::python_selection::types::JobResolutions;
use sqlbuild_selector_syntax::selector::errors::SelectorError;

/// [`attach_python_jobs`](crate::python_selection::main::attach_python_jobs::attach_python_jobs), resolving each job selection not yet in `resolved` and adding it there, so planning several members on one graph resolves each selection once.
pub fn attach_python_jobs_once(
    sql: SqlSelectionGraph<'_>,
    python: &PythonSelectionGraph,
    catalog: BTreeMap<String, JobSelection>,
    resolved: &RefCell<JobResolutions>,
) -> ProjectGraph {
    let kinds: BTreeMap<&str, &str> = python
        .nodes
        .iter()
        .map(|node| (node.name.as_str(), node.kind.as_str()))
        .collect();
    attach_jobs_with(sql.graph.clone(), catalog, |graph, select, exclude| {
        let key: (Vec<String>, Vec<String>) = (select.to_vec(), exclude.to_vec());
        if let Some(keys) = resolved.borrow().get(&key) {
            return keys.clone();
        }
        let context: SelectionContext<'_> = SelectionContext::new(
            SqlSelectionGraph {
                graph,
                sources: sql.sources,
                loads: sql.loads,
                allow_warehouse_round_trips: sql.allow_warehouse_round_trips,
            },
            python,
        );
        let keys: Result<BTreeSet<ObjectKey>, SelectorError> =
            run_selection(&context, select, exclude).map(|selection| job_keys(selection, &kinds));
        resolved.borrow_mut().insert(key, keys.clone());
        keys
    })
}
