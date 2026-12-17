//! Plan fixes without exposing any unverified intermediate source on disk.

use crate::rules::_helpers::fix::fix_session::FixSession;
use crate::rules::_helpers::fix::fix_session::result;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_host::entries::models::AdapterHost;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::types::ErrorId;

/// Plan fixes without exposing any unverified intermediate source on disk.
pub fn plan_rule_fixes<'py>(
    project_dir: &Bound<'py, PyAny>,
    files: &Bound<'py, PyAny>,
    config: &Bound<'py, PyAny>,
    adapter: &Bound<'py, PyAny>,
    discovered_inputs: &Bound<'py, PyAny>,
    enabled: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project_dir.py();
    let files = files.clone().cast_into::<PyDict>()?;
    if !enabled.is_truthy()? {
        return result(&files, &[], &[]);
    }
    let adapter = adapter.clone();
    let inputs = discovered_inputs.clone();
    if !adapter.is_instance(&host_entry(py, AdapterHost::BaseAdapter)?)? || inputs.is_none() {
        return Err(PyErr::from_value(
            error_class(py, ErrorId::ProjectCompile)?
                .call1(("format --fix requires discovered compiler inputs and an adapter",))?,
        ));
    }
    FixSession {
        project_dir: project_dir.clone(),
        original: files,
        config: config.clone(),
        adapter,
        inputs,
        reports: Vec::new(),
        blocked: PyDict::new(py),
        skipped: PyDict::new(py),
        baseline: None,
        baseline_facts: None,
    }
    .run()
}
