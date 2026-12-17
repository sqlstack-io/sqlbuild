//! Register the target writer functions and classes.

use crate::compile_command::_helpers::artifacts::target_writer::write_static_compile_target;
use crate::compile_command::main::artifacts::write_compile_target::write_compile_target;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Write the planner's compiled output files under `target_dir`.
#[pyo3::pyfunction]
#[pyo3(name = "write_compile_target", signature = (**options))]
fn write_compile_target_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "write_compile_target",
            options,
            (&["target_dir", "adapter", "plan_output"], &["manifest"]),
        )?;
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
    module.add_function(wrap_pyfunction!(write_compile_target_keywords, module)?)
}
