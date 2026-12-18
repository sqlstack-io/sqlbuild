//! A project discovered and compiled for one target, as a location publishes it, without its rules.

use std::path::Path;

use pyo3::IntoPyObject;
use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::command_runtime::main::resolve_cli_adapter::resolve_cli_adapter;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::discovery::models::SecretPolicy;

use crate::compile_driver::main::setup::target_compiled_phase::target_compiled_phase;
use crate::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;

/// The project in `project_dir`, discovered leaving missing provider secrets to the runs that use them, and its compiled phase for `target`; `None` once a project that fails to compile has said why on stderr.
pub fn discovered_target_project<'py>(
    py: Python<'py>,
    (project_dir, target): (&Path, &str),
) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
    match compiled_target_project(py, (project_dir, target)) {
        Ok(project) => Ok(Some(project)),
        Err(error) if error.is_instance_of::<PyException>(py) => {
            let message = format!("Compiling the project for {target} failed: {error}\n");
            write_console(py, "stderr", &message)?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// The discovered project in `project_dir` and its compiled phase for `target`.
fn compiled_target_project<'py>(
    py: Python<'py>,
    (project_dir, target): (&Path, &str),
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let project_dir: Bound<'py, PyAny> = project_dir.into_pyobject(py)?.into_any();
    let options: [(&str, Bound<'py, PyAny>); 2] = [
        ("project_dir", project_dir.clone()),
        (
            "secret_policy",
            PyString::new(py, SecretPolicy::Defer.name()).into_any(),
        ),
    ];
    let discovered: Bound<'py, PyAny> = discover_project_inputs(py, Some(keywords(py, &options)?))?;
    let adapter: Bound<'py, PyAny> = resolve_cli_adapter(
        &resolve_effective_adapter_name(
            &native_field(&discovered, "project_config")?,
            &native_field(&discovered, "local_config")?,
        )?,
        &project_dir,
    )?;
    let target = PyString::new(py, target).into_any();
    let compiled = target_compiled_phase((&discovered, &adapter), &target, None)?;
    Ok((discovered, compiled))
}
