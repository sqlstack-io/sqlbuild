//! The Python entries for `build_test_command_plan` and `resolve_static_relation_context`.

use crate::planner_entries::_helpers::plans::command_plans::build_test_command_plan;
use crate::planner_entries::main::plans::resolve_static_relation_context::static_relation_context;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::python_entry;

const BUILD_TEST_COMMAND_PLAN_OPTIONS: (&[&str], &[&str]) = (
    &["project", "dialect", "scope", "relations"],
    &["case_name"],
);

/// Project selected SQL tests from canonical static state.
#[python_entry("build_test_command_plan", keywords = BUILD_TEST_COMMAND_PLAN_OPTIONS)]
fn build_test_command_plan_keywords<'py>(
    args: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    build_test_command_plan(
        (&args.value("project")?, &args.value("dialect")?),
        (&args.value("scope")?, &args.value("relations")?),
        &args.value("case_name")?,
    )
}

/// Resolve canonical locations and source routing without warehouse inventory.
#[python_entry]
#[pyfunction]
#[pyo3(signature = (**kwargs))]
fn resolve_static_relation_context<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "resolve_static_relation_context",
        kwargs,
        (
            &["project", "dialect", "scope"],
            &[
                "deferral",
                "project_config",
                "local_config",
                "relation_keys",
            ],
        ),
    )?;
    static_relation_context(
        (
            args.value("project")?,
            Dialect::passed(args.value("dialect")?)?,
            args.value("scope")?,
        ),
        args.value("deferral")?,
        (args.value("project_config")?, args.value("local_config")?),
        args.value("relation_keys")?,
    )
}
