//! Register the pipeline entries functions and classes.

use crate::compile_driver::_helpers::setup::pipeline_entries::resolve_compile_analysis_selection;
use crate::compile_driver::main::setup::plan_has_executable_work::plan_has_executable_work;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Return whether a planned build has runtime work to execute.
#[python_entry("plan_has_executable_work", keywords = (&["plan"], &["python_plan_entries"]))]
fn plan_has_executable_work_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<bool> {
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
    Ok(())
}
