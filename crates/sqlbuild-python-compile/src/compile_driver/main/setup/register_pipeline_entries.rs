//! Register the pipeline entries functions and classes.

use crate::compile_driver::_helpers::setup::pipeline_entries::resolve_compile_analysis_selection;
use crate::compile_driver::main::setup::plan_has_executable_work::plan_has_executable_work;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Return whether a planned build has runtime work to execute.
#[pyo3::pyfunction]
#[pyo3(name = "plan_has_executable_work", signature = (**options))]
fn plan_has_executable_work_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<bool> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "plan_has_executable_work",
            options,
            (&["plan"], &["python_plan_entries"]),
        )?;
    plan_has_executable_work(
        &arguments.value("plan")?,
        &arguments.value("python_plan_entries")?,
    )
}

/// Register the pipeline entries functions and classes.
pub fn register_pipeline_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        resolve_compile_analysis_selection,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(plan_has_executable_work_keywords, module)?)
}
