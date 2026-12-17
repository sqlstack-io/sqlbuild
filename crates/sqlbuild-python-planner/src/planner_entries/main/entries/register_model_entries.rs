//! Register the model entries functions and classes.

use crate::planner_entries::_helpers::entries::model_entries::scope_overlaps;
use crate::planner_entries::main::entries::plan_model::plan_model;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Detect changes and build a plan entry and warnings for a single model.
#[pyo3::pyfunction]
#[pyo3(name = "plan_model", signature = (**kwargs))]
fn plan_model_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<(pyo3::Bound<'py, pyo3::PyAny>, pyo3::Bound<'py, pyo3::PyAny>)> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "plan_model",
        kwargs,
        (
            &[
                "model",
                "snapshot",
                "dialect",
                "context",
                "sql_analysis_enabled",
                "query_change_tracking",
                "full_refresh",
                "cursor_overrides",
            ],
            &["external_sql_reference_resolver"],
        ),
    )?;
    plan_model(
        (&args.value("model")?, &args.value("snapshot")?),
        (&args.value("dialect")?, &args.value("context")?),
        (
            &args.value("sql_analysis_enabled")?,
            &args.value("query_change_tracking")?,
            &args.value("full_refresh")?,
        ),
        (
            &args.value("cursor_overrides")?,
            &args.value("external_sql_reference_resolver")?,
        ),
    )
}

/// Register the model entries functions and classes.
pub fn register_model_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(plan_model_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(scope_overlaps, module)?)
}
