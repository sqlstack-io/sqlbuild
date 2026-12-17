//! Add the execution plan entry point.

use crate::planner_entries::main::plans::build_execution_plan::build_execution_plan;
use crate::planner_warehouse::models::PlannerReads;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::python_entry;

const BUILD_EXECUTION_PLAN_OPTIONS: (&[&str], &[&str]) = (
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
);

/// Python entry for `build_execution_plan`.
#[python_entry("build_execution_plan", keywords = BUILD_EXECUTION_PLAN_OPTIONS)]
fn build_execution_plan_keywords<'py>(args: KeywordArguments<'py>) -> PyResult<Bound<'py, PyAny>> {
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
