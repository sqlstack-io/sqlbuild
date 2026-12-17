//! Build the execution plan for one selection against live warehouse state.

use crate::planner_entries::_helpers::plans::execution_plan::planned_output;
use crate::planner_entries::_helpers::plans::execution_plan::scopes_and_cursor_overrides;
use crate::planner_entries::_helpers::plans::test_planning::start_scope_planning;
use crate::planner_phases::main::inputs::class_field::class_field;
use crate::planner_phases::models::PlannerRuntime;
use crate::planner_warehouse::models::PlannerReads;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::build_command::main::utc_now::utc_now;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::planner_scope::models::PlannerScopeResolution;

/// Python entry for `build_execution_plan`.
#[pyfunction]
#[pyo3(name = "build_execution_plan", signature = (**kwargs))]
pub fn build_execution_plan_keywords<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "build_execution_plan",
        kwargs,
        (
            &[
                "project",
                "dialect",
                "reads",
                "selection",
                "overrides",
                "deferral",
                "policies",
            ],
            &[
                "on_progress",
                "project_config",
                "local_config",
                "node_results_locations",
                "own_tables_location",
            ],
        ),
    )?;
    build_execution_plan(
        (
            &args.value("project")?,
            &Dialect::passed(args.value("dialect")?)?,
            &PlannerReads::passed(args.value("reads")?)?,
        ),
        (
            &args.value("selection")?,
            &args.value("overrides")?,
            &args.value("policies")?,
        ),
        (
            &args.value("deferral")?,
            &args.value("on_progress")?,
            (&args.value("project_config")?, &args.value("local_config")?),
        ),
        (
            args.value("node_results_locations")?.extract()?,
            args.value("own_tables_location")?.extract()?,
        ),
    )
}

/// Build the execution plan for one selection through the plan's warehouse reads; `on_progress` and the configs are Python `None` when not given.
pub fn build_execution_plan<'py>(
    (project, dialect, reads): (
        &Bound<'py, PyAny>,
        &Bound<'py, Dialect>,
        &Bound<'py, PlannerReads>,
    ),
    (selection, overrides, policies): (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (deferral, on_progress, (project_config, local_config)): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    ),
    (node_results_locations, own_tables_location): (
        Option<Vec<(Option<String>, Option<String>)>>,
        Option<(Option<String>, Option<String>)>,
    ),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project.py();
    let runtime = Bound::new(
        py,
        PlannerRuntime {
            project: project.clone().unbind(),
            dialect: dialect.clone().unbind(),
            reads: reads.clone().unbind(),
            project_config: project_config.clone().unbind(),
            local_config: local_config.clone().unbind(),
            on_progress: on_progress.clone().unbind(),
            invocation_time: utc_now(py)?.unbind(),
            node_results_locations,
            own_tables_location,
        },
    )?
    .into_any();
    let (scopes, overrides) =
        scopes_and_cursor_overrides(project, (selection, overrides, policies))?;
    let inspection = class_field(&scopes, |s: &PlannerScopeResolution| &s.inspection_scope)?;
    let test_planning = start_scope_planning(
        (project, dialect.clone()),
        (&inspection, reads),
        native_field(policies, "plan_sql_tests")?.is_truthy()?,
    )?;
    let planned = reads.get().reads().within_inspection(py, &mut || {
        planned_output(
            (project, dialect, reads),
            (policies, deferral, on_progress),
            (&runtime, &scopes, &overrides),
            test_planning.get(),
        )
    });
    let joined = test_planning.get().result(py);
    let planned = planned?;
    joined?;
    Ok(planned)
}
