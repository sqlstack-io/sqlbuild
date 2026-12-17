//! Register the pipeline entries functions and classes.

use crate::compile_driver::_helpers::setup::pipeline_entries::resolve_compile_analysis_selection;
use crate::compile_driver::main::setup::plan_has_executable_work::plan_has_executable_work_entry;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the pipeline entries functions and classes.
pub fn register_pipeline_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(plan_has_executable_work_entry, module)?)?;
    module.add_function(wrap_pyfunction!(
        resolve_compile_analysis_selection,
        module
    )?)?;
    Ok(())
}
