//! A plan whose selected model sinks each say what they will do on the build's target.

use std::collections::HashMap;

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyTuple;
use sqlbuild_python_base::records::main::fields::replaced::replaced;

use crate::compile_driver::_helpers::setup::planned_sinks::{selected_sinks, sink_entries};

/// `plan`, `project`'s plan output, with a `SinkPlanEntry` for each sink it selects, in project order: whether it delivers on the build's target, from this run's model or its existing table, whether its model's full refresh reloads it, and whether `select` names it.
pub fn with_planned_sinks<'py>(
    discovered: &Bound<'py, PyAny>,
    project: &Bound<'py, PyAny>,
    (plan, select): (&Bound<'py, PyAny>, &[String]),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    let selected: HashMap<String, bool> = selected_sinks(project, plan, select)?;
    if selected.is_empty() {
        return Ok(plan.clone());
    }
    let entries: Vec<Bound<'py, PyAny>> = sink_entries(discovered, project, plan, &selected)?;
    replaced(
        plan,
        &[("sink_entries", PyTuple::new(py, entries)?.into_any())],
    )
}
