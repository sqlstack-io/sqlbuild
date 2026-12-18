//! Return adapter-qualified runtime relations required by selected Python nodes.

use crate::compile_driver::_helpers::setup::relation_targets::RefKinds;
use crate::compile_driver::_helpers::setup::relation_targets::planned_relation_refs;
use crate::compile_driver::_helpers::setup::relation_targets::resolved_relation;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::python_entry;

/// Return adapter-qualified runtime relations required by selected Python nodes.
#[python_entry("build_python_relation_targets", keywords = (&["adapter", "project", "plan_output"], &["required_refs"]))]
pub fn build_python_relation_targets<'py>(
    adapter: &Bound<'py, PyAny>,
    project: &Bound<'py, PyAny>,
    plan_output: &Bound<'py, PyAny>,
    required_refs: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = adapter.py();
    let kinds: RefKinds<'py> = RefKinds::load(py)?;
    let adapter: Bound<'py, PyAny> = adapter.clone();
    let project: Bound<'py, PyAny> = project.clone();
    let plan_output: Bound<'py, PyAny> = plan_output.clone();
    let required: Bound<'py, PyAny> = required_refs.clone();
    let refs: Bound<'py, PyAny> = if required.is_none() {
        planned_relation_refs(&plan_output, &kinds)?
    } else {
        required
    };
    let targets: Bound<'py, PyDict> = PyDict::new(py);
    for reference in refs.try_iter()? {
        let reference: Bound<'py, PyAny> = reference?;
        let relation: Bound<'py, PyAny> =
            resolved_relation((&adapter, &project, &plan_output), &reference, &kinds)?;
        targets.set_item(reference, relation)?;
    }
    Ok(targets)
}
