//! Register the maximum safety functions and classes.

use crate::planner_resolution::_helpers::safety::maximum_safety::apply_maximum_start_policy_keywords;
use crate::planner_resolution::main::safety::maximum_allowed_start::maximum_allowed_start;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// `maximum_allowed_start` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "maximum_allowed_start", signature = (**kwargs))]
fn maximum_allowed_start_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<String> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "maximum_allowed_start",
        kwargs,
        (
            &[
                "discovered_value",
                "cursor_grain",
                "invocation_time",
                "max_ahead",
            ],
            &[],
        ),
    )?;
    maximum_allowed_start(
        &args.value("discovered_value")?,
        &args.value("cursor_grain")?,
        &args.value("invocation_time")?,
        &args.value("max_ahead")?,
    )
}

/// Register the maximum safety functions and classes.
pub fn register_maximum_safety(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(maximum_allowed_start_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(
        apply_maximum_start_policy_keywords,
        module
    )?)
}
