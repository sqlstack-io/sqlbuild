//! A plan pipeline whose loads carry a refusal when the load identity can't write their destination.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;

/// `pipeline` with each load the target's load identity can't write refused, checked on its own connection.
pub fn with_load_privileges<'py>(
    pipeline: &Bound<'py, PyAny>,
    (adapter, connection_config): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    loader_connection_config: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = pipeline.py();
    let plan: Bound<'py, PyAny> = native_field(pipeline, "plan_output")?;
    if !native_field(&plan, "load_entries")?.is_truthy()?
        && !native_field(&plan, "source_load_entries")?.is_truthy()?
    {
        return Ok(pipeline.clone());
    }
    let checked: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::RefuseUnwritableLoads)?,
        &[
            ("plan", plan),
            ("adapter", adapter.clone()),
            ("connection_config", connection_config.clone()),
            ("loader_connection_config", loader_connection_config.clone()),
        ],
    )?;
    replaced(pipeline, &[("plan_output", checked)])
}
