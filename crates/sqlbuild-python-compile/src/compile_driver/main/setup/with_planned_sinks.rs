//! A plan pipeline whose selected model sinks each say what they will do on the build's target.

use std::collections::HashSet;

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyTuple;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;

use crate::compile_driver::_helpers::setup::planned_sinks::{selected_sinks, sink_entries};

/// `pipeline` with a `SinkPlanEntry` for each sink its plan selects, in project order: whether it delivers on the build's target, from this run's model or its existing table, and whether its model's full refresh reloads it.
pub fn with_planned_sinks<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = pipeline.py();
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let selected: HashSet<String> = selected_sinks(&plan)?;
    if selected.is_empty() {
        return Ok(pipeline.clone());
    }
    let entries: Vec<Bound<'py, PyAny>> = sink_entries(
        discovered,
        &native_field(pipeline, "project")?,
        &plan,
        &selected,
    )?;
    let plan: Bound<'py, PyAny> = replaced(
        &plan,
        &[("sink_entries", PyTuple::new(py, entries)?.into_any())],
    )?;
    replaced(pipeline, &[("plan_output", plan)])
}
