//! Register the orchestration functions and classes.

use crate::planner_resolution::_helpers::references::orchestration::resolve_model_hook_entries;
use crate::planner_resolution::_helpers::references::orchestration::resolve_model_sql_of;
use crate::planner_resolution::main::references::resolve_function_sql::resolve_function_sql;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// `resolve_function_sql` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "resolve_function_sql", signature = (**kwargs))]
fn resolve_function_sql_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "resolve_function_sql",
        kwargs,
        (
            &[
                "dialect",
                "function",
                "model_locations",
                "seed_locations",
                "function_locations",
                "source_map",
                "source_warehouse_columns",
                "star_exclude_keyword",
            ],
            &[],
        ),
    )?;
    resolve_function_sql(
        (&args.value("dialect")?, &args.value("function")?),
        (
            &args.value("model_locations")?,
            &args.value("seed_locations")?,
            &args.value("function_locations")?,
        ),
        (
            &args.value("source_map")?,
            &args.value("source_warehouse_columns")?,
            &args.value("star_exclude_keyword")?,
        ),
    )
}

/// Register the orchestration functions and classes.
pub fn register_orchestration(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(resolve_model_sql_of, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_function_sql_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_model_hook_entries, module)?)
}
