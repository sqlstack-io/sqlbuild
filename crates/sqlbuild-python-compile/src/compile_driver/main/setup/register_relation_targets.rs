//! Register the relation targets functions and classes.

use crate::compile_driver::main::setup::build_python_relation_targets::build_python_relation_targets;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Return adapter-qualified runtime relations required by selected Python nodes.
#[python_entry("build_python_relation_targets", keywords = (&["adapter", "project", "plan_output"], &["required_refs"]))]
fn build_python_relation_targets_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    build_python_relation_targets(
        &arguments.value("adapter")?,
        &arguments.value("project")?,
        &arguments.value("plan_output")?,
        &arguments.value("required_refs")?,
    )
}
