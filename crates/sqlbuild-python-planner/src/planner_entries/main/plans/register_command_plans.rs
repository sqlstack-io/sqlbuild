//! Register the command plans functions and classes.

use crate::planner_entries::_helpers::plans::command_plans::build_seed_command_plan_binding;
use crate::planner_entries::_helpers::plans::command_plans::build_test_command_plan;
use crate::planner_entries::_helpers::plans::command_plans::read_selected_seed_fingerprints;
use crate::planner_entries::main::plans::build_audit_command_plan::build_audit_command_plan;
use crate::planner_entries::main::plans::resolve_static_command_scope::resolve_static_command_scope;
use crate::planner_entries::main::plans::resolve_static_relation_context::static_relation_context;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::models::Dialect;

/// Project selected SQL tests from canonical static state.
#[pyo3::pyfunction]
#[pyo3(name = "build_test_command_plan", signature = (**kwargs))]
fn build_test_command_plan_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "build_test_command_plan",
        kwargs,
        (
            &["project", "dialect", "scope", "relations"],
            &["case_name"],
        ),
    )?;
    build_test_command_plan(
        &args.value("project")?,
        &args.value("dialect")?,
        &args.value("scope")?,
        &args.value("relations")?,
        &args.value("case_name")?,
    )
}

/// Register the command plans functions and classes.
pub fn register_command_plans(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(resolve_static_command_scope, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_static_relation_context, module)?)?;
    module.add_function(wrap_pyfunction!(build_audit_command_plan, module)?)?;
    module.add_function(wrap_pyfunction!(build_test_command_plan_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(build_seed_command_plan_binding, module)?)?;
    module.add_function(wrap_pyfunction!(read_selected_seed_fingerprints, module)?)
}

/// Resolve canonical locations and source routing without warehouse inventory.
#[pyfunction]
#[pyo3(signature = (**kwargs))]
pub fn resolve_static_relation_context<'py>(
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
