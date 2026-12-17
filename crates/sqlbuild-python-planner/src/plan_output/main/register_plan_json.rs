//! Register the plan json functions and classes.

use crate::plan_output::constants::CHANGED_KEY;
use crate::plan_output::main::format_plan_json::format_plan_json;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_core::plan_display::constants::SYNCED_COPY_KEY;
use sqlbuild_python_base::boundary::models::KeywordArguments;

/// Register the plan json functions and classes.
pub fn register_plan_json(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(format_plan_json_keywords, module)?)
}

/// Python entry for `format_plan_json`; options not passed take their defaults.
#[pyfunction]
#[pyo3(name = "format_plan_json", signature = (**options))]
pub fn format_plan_json_keywords(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<String> {
    let arguments: KeywordArguments<'_> = KeywordArguments::read(
        py,
        "format_plan_json",
        options,
        (
            &["plan"],
            &["python_plan_entries", SYNCED_COPY_KEY, CHANGED_KEY],
        ),
    )?;
    let passed = |name: &str| -> PyResult<Option<Bound<'_, PyAny>>> {
        if arguments.passed(name)? {
            arguments.value(name).map(Some)
        } else {
            Ok(None)
        }
    };
    format_plan_json(
        arguments.value("plan")?,
        passed("python_plan_entries")?,
        passed(SYNCED_COPY_KEY)?,
        passed(CHANGED_KEY)?,
    )
}
