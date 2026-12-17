//! `build_scenario_execution_plan` as a function of `module`.

use crate::planner_scenario::_helpers::execution::build_scenario_execution_plan;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const BUILD_SCENARIO_EXECUTION_PLAN_OPTIONS: (&[&str], &[&str]) = (
    &[
        "scenario",
        "project",
        "dialect",
        "graph_plan",
        "relation_plan",
        "source_lexical_syntax",
    ],
    &[
        "snapshot",
        "source_warehouse_columns",
        "sql_analysis_enabled",
    ],
);

/// `build_scenario_execution_plan` for Python callers.
#[python_entry("build_scenario_execution_plan", keywords = BUILD_SCENARIO_EXECUTION_PLAN_OPTIONS)]
fn build_scenario_execution_plan_keywords<'py>(
    args: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    build_scenario_execution_plan(
        (
            &args.value("scenario")?,
            &args.value("project")?,
            &args.value("dialect")?,
        ),
        (&args.value("graph_plan")?, &args.value("relation_plan")?),
        (
            &args.value("source_lexical_syntax")?,
            &args.value("snapshot")?,
        ),
        (
            &args.value("source_warehouse_columns")?,
            &args.value("sql_analysis_enabled")?,
        ),
    )
}
