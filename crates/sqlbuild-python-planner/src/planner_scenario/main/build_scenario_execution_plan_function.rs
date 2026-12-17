//! `build_scenario_execution_plan` as a function of `module`.

use crate::planner_scenario::_helpers::execution::build_scenario_execution_plan;

/// `build_scenario_execution_plan` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "build_scenario_execution_plan", signature = (**kwargs))]
fn build_scenario_execution_plan_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "build_scenario_execution_plan",
        kwargs,
        (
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
        ),
    )?;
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

/// `build_scenario_execution_plan` as a function of `module`.
pub fn build_scenario_execution_plan_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(build_scenario_execution_plan_keywords, module)
}
