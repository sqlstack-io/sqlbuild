//! Register the target writer functions and classes.

use crate::compile_command::_helpers::artifacts::target_writer::write_static_compile_target;
use crate::compile_command::main::artifacts::write_compile_target::write_compile_target;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Write the planner's compiled output files under `target_dir`.
#[python_entry("write_compile_target", keywords = (&["target_dir", "adapter", "plan_output"], &["manifest"]))]
fn write_compile_target_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    write_compile_target(
        &arguments.value("target_dir")?,
        &arguments.value("adapter")?,
        &arguments.value("plan_output")?,
        &arguments.value("manifest")?,
    )
}

/// Register the target writer functions and classes.
pub fn register_target_writer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(write_static_compile_target, module)?)?;
    Ok(())
}
