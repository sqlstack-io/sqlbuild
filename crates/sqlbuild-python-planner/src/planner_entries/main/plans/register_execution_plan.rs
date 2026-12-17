//! Add the execution plan entry point.

use crate::planner_entries::main::plans::build_execution_plan::build_execution_plan;
use crate::planner_warehouse::models::PlannerReads;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::models::Dialect;

/// Add the execution plan entry point.
pub fn register_execution_plan(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(build_execution_plan_keywords, module)?)
}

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
