//! Register the pipeline entries functions and classes.

use crate::compile_driver::_helpers::setup::pipeline_entries::resolve_compile_analysis_selection;
use crate::compile_driver::main::setup::plan_has_executable_work::plan_has_executable_work_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the pipeline entries functions and classes.
pub fn register_pipeline_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(plan_has_executable_work_entry, module)?,
            wrap_pyfunction!(resolve_compile_analysis_selection, module)?,
        ],
    )?;
    Ok(())
}
