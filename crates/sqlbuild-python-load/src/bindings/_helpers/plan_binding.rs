//! `plan_sqlload_project`: SQLLoad's plan of a project from Python, with the GIL released while it plans.

use pyo3::prelude::{Bound, PyResult, pyfunction};
use pyo3::types::PyDict;
use serde_json::json;
use sqlload::loader::models::PlanOptions;

use crate::bindings::_helpers::run_binding::{LoadPlan, detached_load};
use crate::runs::main::plan_project::plan_project;
use crate::runs::models::PlannedProject;

/// Plan `project` (SQLLoad TOML), its targets writing through `sessions`, as a plan that never loads, so it runs no source query only a load needs; `{lines, ready, tables, missing}` as JSON.
#[pyfunction]
#[pyo3(signature = (*, project, sessions, plan))]
pub(crate) fn plan_sqlload_project(
    project: &str,
    sessions: &Bound<'_, PyDict>,
    plan: LoadPlan,
) -> PyResult<String> {
    let planned: PlannedProject = detached_load(
        (project, sessions),
        plan,
        |project, (connections, options, require)| {
            let options = PlanOptions {
                plan_only: true,
                ..options
            };
            plan_project(&project, connections, (options, require))
        },
    )?;
    Ok(json!({
        "lines": planned.lines,
        "ready": planned.ready,
        "tables": planned.tables,
        "missing": planned.missing,
    })
    .to_string())
}
