//! A plan pipeline whose loads carry a refusal when the load identity can't write their destination.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;

use crate::compile_attachment::main::resolved_target::resolved_target;
use crate::compile_driver::main::setup::project_target_settings::project_target_settings;
use crate::compile_driver::models::TargetSettingsValues;

/// `pipeline` with each load the target's load identity can't write refused, checked on its own connection in the target's database.
pub fn with_load_privileges<'py>(
    discovered: &Bound<'py, PyAny>,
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
    let project: Bound<'py, PyAny> = native_field(pipeline, "project")?;
    let target: TargetSettingsValues =
        project_target_settings(discovered, &project, (connection_config, adapter))?;
    let (target_name, target_config) = resolved_target(
        discovered,
        &native_field(&project, "effective_target_name")?,
    )?;
    let checked: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::RefuseUnwritableLoads)?,
        &[
            ("plan", plan),
            ("adapter", adapter.clone()),
            ("connection_config", connection_config.clone()),
            ("loader_connection_config", loader_connection_config.clone()),
            (
                "load_connection_name",
                load_connection_name(&target_config)?.into_bound_py_any(py)?,
            ),
            ("target", target_name),
            ("database", target.database.into_bound_py_any(py)?),
        ],
    )?;
    replaced(pipeline, &[("plan_output", checked)])
}

/// The name of the connection the target's loads write through: its `loader_connection`, else its `connection`; `None` for an inline one or without named targets.
fn load_connection_name(target_config: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if target_config.is_none() {
        return Ok(None);
    }
    for field in ["loader_connection", "connection_name"] {
        let value: Bound<'_, PyAny> = native_field(target_config, field)?;
        if value.is_instance_of::<PyString>() {
            return Ok(Some(value.extract()?));
        }
        if !value.is_none() {
            return Ok(None);
        }
    }
    Ok(None)
}
