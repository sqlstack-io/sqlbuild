//! A plan pipeline whose sinks carry a refusal when their connection's identity can't write their destination.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyDictMethods, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_front::compile_driver::main::planned_sink_writes::planned_sink_writes;

/// `pipeline` with each sink its connection's identity can't write refused, checked on that connection.
pub fn with_sink_privileges<'py>(
    discovered: &Bound<'py, PyAny>,
    pipeline: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = pipeline.py();
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let target: String = native_field(&project, "effective_target_name")?
        .extract::<Option<String>>()?
        .unwrap_or_default();
    let sinks: Bound<'py, PyDict> = planned_sink_writes(discovered, (&project, &plan), &target)?;
    if sinks.is_empty() {
        return Ok(pipeline.clone());
    }
    let checked: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::RefuseUnwritableSinks)?,
        &[("plan", plan), ("sinks", sinks.into_any())],
    )?;
    replaced(pipeline, &[("plan_output", checked)])
}
