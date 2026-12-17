//! Adapter resolution for CLI commands, with adapter configuration failures as `C601`.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::wrap_pyfunction;
use sqlbuild_host::entries::models::AdapterHost;
use std::cell::RefCell;

use crate::command_runtime::types::CommandPathKeys;

use crate::boundary::main::call_with::call_with;
use crate::native_host::main::host_entry::host_entry;
use crate::records::main::construct::error_class::error_class;
use crate::records::main::fields::field::field as native_field;
use crate::records::main::registry::add_functions::add_functions;
use crate::records::types::ErrorId;

const ADAPTER_CONFIGURATION_CODE: &str = "C601";

thread_local! {
    /// The running command's resolved adapters' `local_database_path_key`, by project directory and adapter name; `None` outside a command.
    pub(crate) static COMMAND_PATH_KEYS: RefCell<Option<CommandPathKeys>> = const { RefCell::new(None) };
}

/// `CliUserError(error.message, code="C601", help=error.help)` raised from `error`.
fn cli_adapter_error(py: Python<'_>, error: &PyErr) -> PyResult<PyErr> {
    let value: Bound<'_, PyAny> = error.value(py).clone().into_any();
    let keywords: Bound<'_, PyDict> = PyDict::new(py);
    keywords.set_item("code", ADAPTER_CONFIGURATION_CODE)?;
    keywords.set_item("help", native_field(&value, "help")?)?;
    let raised: PyErr = PyErr::from_value(
        error_class(py, ErrorId::CliUser)?
            .call((native_field(&value, "message")?,), Some(&keywords))?,
    );
    raised.set_cause(py, Some(error.clone_ref(py)));
    Ok(raised)
}

/// The registered adapter for `adapter_name`, resolved through the adapter registry.
pub(crate) fn resolve_cli_adapter<'py>(
    adapter_name: &Bound<'py, PyAny>,
    project_dir: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = adapter_name.py();
    let resolved: PyResult<Bound<'py, PyAny>> = call_with(
        &host_entry(py, AdapterHost::ResolveAdapter)?,
        &[
            ("adapter_name", adapter_name.clone()),
            ("project_dir", project_dir.clone()),
        ],
    );
    match resolved {
        Err(error) if error.is_instance(py, &host_entry(py, AdapterHost::AdapterUserError)?) => {
            Err(cli_adapter_error(py, &error)?)
        }
        Ok(adapter) => {
            if COMMAND_PATH_KEYS.with_borrow(Option::is_some) {
                let entry: (String, String) = path_key_entry(adapter_name, project_dir)?;
                let key: Option<String> =
                    native_field(&adapter, "local_database_path_key")?.extract()?;
                COMMAND_PATH_KEYS.with_borrow_mut(|keys| {
                    if let Some(keys) = keys {
                        keys.insert(entry, key);
                    }
                });
            }
            Ok(adapter)
        }
        resolved => resolved,
    }
}

/// The connection key naming the local database file of the adapter `adapter_name` resolves to, when it has one.
pub(crate) fn local_database_path_key(
    adapter_name: &Bound<'_, PyAny>,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    let entry: (String, String) = path_key_entry(adapter_name, project_dir)?;
    let recorded: Option<Option<String>> = COMMAND_PATH_KEYS
        .with_borrow(|keys| keys.as_ref().and_then(|keys| keys.get(&entry).cloned()));
    if let Some(key) = recorded {
        return Ok(key);
    }
    native_field(
        &resolve_cli_adapter(adapter_name, project_dir)?,
        "local_database_path_key",
    )?
    .extract()
}

fn path_key_entry(
    adapter_name: &Bound<'_, PyAny>,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<(String, String)> {
    Ok((
        project_dir.str()?.extract()?,
        adapter_name.str()?.extract()?,
    ))
}

/// Resolve an adapter name from project config to an adapter instance.
#[pyfunction]
#[pyo3(signature = (*, adapter_name, project_dir = None))]
fn resolve_adapter<'py>(
    adapter_name: &Bound<'py, PyAny>,
    project_dir: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let project_dir: Bound<'py, PyAny> =
        project_dir.unwrap_or_else(|| adapter_name.py().None().into_bound(adapter_name.py()));
    resolve_cli_adapter(adapter_name, &project_dir)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(resolve_adapter, module)?])?;
    Ok(())
}
