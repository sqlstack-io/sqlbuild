//! A plan pipeline whose loads carry SQLLoad's plan of them, planned through the target's sessions.

use std::collections::{BTreeSet, HashMap};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyFrozenSet;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_front::compile_driver::main::planned_load_projects::planned_load_projects;
use sqlbuild_python_front::cursor::main::overrides::sqlload_window::sqlload_window;

use crate::compile_driver::_helpers::setup::python_plan_entries::{node_graph, upstream_names};
use crate::compile_driver::constants::READ_SIDE_PHASE;
use crate::compile_driver::main::setup::project_target_settings::project_target_settings;
use crate::compile_driver::models::TargetSettingsValues;

/// `pipeline` with SQLLoad's plan lines on each load its plan runs, a load that sets a cursor column planned over the run's cursor window, a type change needing a table rebuild planned to go ahead when `rebuild_allowed`, except a load fed by Python that runs after the SQL, whose files exist only once it has run; planned through the sessions the build loads through (the target's `loader_connection`, else its connection); a load leaving out a source's table fails.
pub fn with_planned_loads<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
    (adapter, connection_config, loader_connection_config): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    rebuild_allowed: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = pipeline.py();
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    if !native_field(&plan, "load_entries")?.is_truthy()? {
        return Ok(pipeline.clone());
    }
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let target: TargetSettingsValues =
        project_target_settings(discovered, &project, (connection_config, adapter))?;
    let target_name: String = match &target.name {
        Some(name) => name.clone(),
        None => native_field(&project, "effective_target_name")?
            .extract::<Option<String>>()?
            .unwrap_or_default(),
    };
    let projects = planned_load_projects(
        discovered,
        (&project, &plan),
        (&target_name, target.loader_schema()),
        (connection_config, loader_connection_config),
    )?;
    let deferred: Bound<'py, PyAny> =
        PyFrozenSet::new(py, after_sql_loads(discovered, pipeline, &plan)?)?.into_any();
    let window = sqlload_window(&native_field(&plan, "cursor_overrides")?)?;
    let planned: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::PlanLoads)?,
        &[
            ("plan", plan),
            ("projects", projects.into_any()),
            ("adapter", adapter.clone()),
            ("connection_config", connection_config.clone()),
            ("loader_connection_config", loader_connection_config.clone()),
            ("base_connection", py.None().into_bound(py)),
            ("deferred", deferred),
            (
                "window",
                pyo3::IntoPyObjectExt::into_bound_py_any(window, py)?,
            ),
            (
                "rebuild_allowed",
                pyo3::IntoPyObjectExt::into_bound_py_any(rebuild_allowed, py)?,
            ),
            (
                "database",
                pyo3::IntoPyObjectExt::into_bound_py_any(target.database.clone(), py)?,
            ),
        ],
    )?;
    replaced(pipeline, &[("plan_output", planned)])
}

/// The loads `plan` runs that depend on a Python node `pipeline` runs after the SQL it reads, or on one with such a node upstream in `discovered`'s Python graph, such as a round-trip loader.
fn after_sql_loads<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
    plan: &Bound<'py, PyAny>,
) -> PyResult<BTreeSet<String>> {
    let mut read_side: BTreeSet<String> = BTreeSet::new();
    for entry in native_field(pipeline, "python_plan_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let phase: String = native_field(&native_field(&entry, "phase")?, "value")?.extract()?;
        if phase == READ_SIDE_PHASE {
            read_side.insert(native_field(&entry, "name")?.extract()?);
        }
    }
    if read_side.is_empty() {
        return Ok(BTreeSet::new());
    }
    let upstream: HashMap<String, Vec<String>> = upstream_names(&node_graph(discovered)?)?;
    let mut loads: BTreeSet<String> = BTreeSet::new();
    for entry in native_field(plan, "load_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let mut pending: Vec<String> = native_field(&entry, "python_deps")?.extract()?;
        let mut seen: BTreeSet<String> = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if read_side.contains(&name) {
                loads.insert(native_field(&entry, "name")?.extract()?);
                break;
            }
            if seen.insert(name.clone()) {
                pending.extend(upstream.get(&name).into_iter().flatten().cloned());
            }
        }
    }
    Ok(loads)
}
