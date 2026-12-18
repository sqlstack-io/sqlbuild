//! Return every planned project relation for hard-coded name warnings, or None when off.

use crate::compile_driver::_helpers::setup::relation_targets::RefKinds;
use crate::compile_driver::_helpers::setup::relation_targets::planned_relation;
use crate::compile_driver::_helpers::setup::relation_targets::planned_relation_refs;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Return every planned project relation for hard-coded name warnings, or None when off.
pub fn build_project_relation_targets<'py>(
    adapter: &Bound<'py, PyAny>,
    plan_output: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    if !native_field(plan_output, "enforce_explicit_references")?.is_truthy()? {
        return Ok(None);
    }
    let py: Python<'py> = plan_output.py();
    let kinds: RefKinds<'py> = RefKinds::load(py)?;
    let targets: Bound<'py, PyDict> = PyDict::new(py);
    for reference in planned_relation_refs(plan_output, &kinds)?.try_iter()? {
        let reference: Bound<'py, PyAny> = reference?;
        let relation: Bound<'py, PyAny> =
            planned_relation(adapter, plan_output, &reference, &kinds)?;
        if !relation.is_none() {
            targets.set_item(reference, relation)?;
        }
    }
    Ok(Some(targets))
}
