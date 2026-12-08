//! The Python functions a build registers on each connection where the adapter keeps them per connection.

use std::collections::{HashMap, HashSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;
use sqlbuild_python_project::compiled_views::main::project::functions::functions;
use sqlbuild_python_project::resource_views::main::function_reads::key::key;
use sqlbuild_python_project::resource_views::main::function_reads::language::language;
use sqlbuild_python_project::resource_views::main::function_reads::name::name;

use crate::planner_changes::main::planner_enum::planner_enum;
use crate::planner_entries::_helpers::plans::plan_output::function_entry;
use crate::planner_entries::constants::{
    FUNCTION_RESOURCE_TYPES, MODEL_RESOURCE_TYPE, PYTHON_FUNCTION_LANGUAGE, VIEW_MATERIALIZATION,
};
use crate::planner_resolution::main::cursor::config_str::config_str;

/// A node as `(resource type, name)`.
type NodeKey = (String, String);

fn node_key(key: &Bound<'_, PyAny>) -> PyResult<NodeKey> {
    Ok((
        native_field(key, "resource_type")?.str()?.extract()?,
        native_field(key, "name")?.extract()?,
    ))
}

/// The Python functions selected nodes call, directly or through unselected views, that the build registers per connection.
pub(crate) fn connection_function_entries<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    (scope, relations, changes): (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = project.py();
    if dialect
        .syntax_value("persists_python_functions")?
        .is_truthy()?
    {
        return Ok(Vec::new());
    }
    let selected: HashSet<NodeKey> = selected_keys
        .try_iter()?
        .map(|key| node_key(&key?))
        .collect::<PyResult<_>>()?;
    let mut upstream: HashMap<NodeKey, Vec<NodeKey>> = HashMap::new();
    let edges = native_field(scope, "upstream_deps")?;
    for (key, deps) in edges.cast::<PyDict>()?.iter() {
        let deps: Vec<NodeKey> = deps
            .try_iter()?
            .map(|dep| node_key(&dep?))
            .collect::<PyResult<_>>()?;
        upstream.insert(node_key(&key)?, deps);
    }
    let mut views: HashSet<String> = HashSet::new();
    for model in compiled_models(project)?.try_iter()? {
        let model = model?;
        if config_str(&model, "materialized")?.eq(VIEW_MATERIALIZATION)? {
            views.insert(name_object(&model)?.extract()?);
        }
    }
    let mut reached: HashSet<NodeKey> = HashSet::new();
    let mut frontier: Vec<NodeKey> = selected.iter().cloned().collect();
    while let Some(current) = frontier.pop() {
        for dep in upstream.get(&current).into_iter().flatten() {
            let walks: bool = FUNCTION_RESOURCE_TYPES.contains(&dep.0.as_str())
                || (dep.0 == MODEL_RESOURCE_TYPE
                    && views.contains(&dep.1)
                    && !selected.contains(dep));
            if walks && reached.insert(dep.clone()) {
                frontier.push(dep.clone());
            }
        }
    }
    let function_changes = native_field(changes, "functions")?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for function in functions(project)?.try_iter()? {
        let function = function?;
        let function_key: NodeKey = node_key(&key(&function)?)?;
        if !reached.contains(&function_key)
            || selected.contains(&function_key)
            || language(&function)?.str()?.extract::<String>()? != PYTHON_FUNCTION_LANGUAGE
        {
            continue;
        }
        let change = function_changes.get_item(name(&function)?)?;
        entries.push(function_entry(
            &function,
            dialect,
            relations,
            (
                native_field(&change, "fingerprint_sql")?,
                py.None().into_bound(py),
                planner_enum(py, RecordId::PlanReason, "no_change")?,
            ),
        )?);
    }
    Ok(entries)
}
