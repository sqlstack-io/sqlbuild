//! Register the future safety functions and classes.

use crate::planner_resolution::_helpers::safety::future_safety::resolve_future_cursor_safety;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// `resolve_future_cursor_safety` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "resolve_future_cursor_safety", signature = (**kwargs))]
fn resolve_future_cursor_safety_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "resolve_future_cursor_safety",
        kwargs,
        (
            &[
                "bounds",
                "cursor_type",
                "cursor_grain",
                "config",
                "invocation_time",
                "has_complete_override",
            ],
            &["input_evidence"],
        ),
    )?;
    resolve_future_cursor_safety(
        &args.value("bounds")?,
        (&args.value("cursor_type")?, &args.value("cursor_grain")?),
        (&args.value("config")?, &args.value("invocation_time")?),
        (
            &args.value("has_complete_override")?,
            &args.value("input_evidence")?,
        ),
    )
}

/// Register the future safety functions and classes.
pub fn register_future_safety(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        resolve_future_cursor_safety_keywords,
        module
    )?)
}
