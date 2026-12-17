//! Register the relation targets functions and classes.

use crate::compile_driver::main::setup::build_python_relation_targets::build_python_relation_targets;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Return adapter-qualified runtime relations required by selected Python nodes.
#[pyo3::pyfunction]
#[pyo3(name = "build_python_relation_targets", signature = (**options))]
fn build_python_relation_targets_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "build_python_relation_targets",
            options,
            (&["adapter", "project", "plan_output"], &["required_refs"]),
        )?;
    build_python_relation_targets(
        &arguments.value("adapter")?,
        &arguments.value("project")?,
        &arguments.value("plan_output")?,
        &arguments.value("required_refs")?,
    )
}

/// Register the relation targets functions and classes.
pub fn register_relation_targets(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        build_python_relation_targets_keywords,
        module
    )?)
}
