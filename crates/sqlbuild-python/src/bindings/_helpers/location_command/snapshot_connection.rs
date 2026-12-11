//! The target's non-secret connection settings and effective warehouses, published with each snapshot for the Connections and location pages.

use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyString};
use serde_json::{Map, Value};
use sqlbuild_orchestration::snapshots::constants::CONNECTION_DOCUMENT;
use sqlbuild_orchestration::snapshots::main::reads::connection_details::connection_details;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_python_front::contracts::models::ConnectionRole;
use std::path::Path;

use crate::bindings::_helpers::command_runtime::connection::{
    local_database_files, project_connection_config,
};
use crate::bindings::_helpers::command_runtime::warehouse_scope::command_warehouse_scope;
use crate::bindings::_helpers::command_runtime::warehouses::{
    WarehouseInputs, effective_warehouses, published_warehouse_names,
};
use crate::bindings::_helpers::query_command::project::ProjectAdapter;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::records::main::fields::field::field;

/// Windows' prefix on a resolved path, which the drive-letter spelling users configure leaves out.
const VERBATIM_PREFIX: &str = r"\\?\";

/// The target's resolved writer connection, before any command group's warehouse applies.
fn resolved_connection<'py>(
    project: &ProjectAdapter<'py>,
    selected_target: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = selected_target.py();
    let none: Bound<'py, PyAny> = py.None().into_bound(py);
    let unscoped: Bound<'py, PyAny> =
        Bound::new(py, command_warehouse_scope(&none, &none, None)?)?.into_any();
    let config = within(&unscoped, |_| {
        project_connection_config(
            &project.discovered,
            (&project.project_dir, selected_target),
            (&none, false),
            ConnectionRole::Writer,
        )
    })?;
    Ok(config.cast_into::<PyDict>()?)
}

/// The connection's text settings; only `connection_details` decides which are published.
fn text_settings(config: &Bound<'_, PyDict>) -> PyResult<Map<String, Value>> {
    let mut settings: Map<String, Value> = Map::new();
    for (key, value) in config.iter() {
        let shown = if value.is_none() {
            Value::Null
        } else if value.is_instance_of::<PyString>() {
            Value::String(value.extract()?)
        } else {
            Value::Bool(true)
        };
        settings.insert(key.extract()?, shown);
    }
    Ok(settings)
}

/// The target's local database files, which a snapshot's file copy leaves out; a connection that cannot be resolved here names none.
pub(super) fn target_database_files(
    project: &ProjectAdapter<'_>,
    selected_target: &Bound<'_, PyAny>,
) -> PyResult<Vec<String>> {
    let py: Python<'_> = selected_target.py();
    match resolved_connection(project, selected_target) {
        Ok(config) => local_database_files(&project.adapter, &config),
        Err(error) if error.is_instance_of::<PyException>(py) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Add the `connection` document, with each command group's warehouse and its origin; a connection that cannot be resolved here, such as one naming an unset secret, publishes none.
pub(super) fn add_connection(
    mut input: SnapshotInput,
    (project, selected_target): (&ProjectAdapter<'_>, &Bound<'_, PyAny>),
) -> PyResult<SnapshotInput> {
    let py: Python<'_> = selected_target.py();
    let config = match resolved_connection(project, selected_target) {
        Ok(config) => config,
        Err(error) if error.is_instance_of::<PyException>(py) => return Ok(input),
        Err(error) => return Err(error),
    };
    let adapter: String = field(&project.adapter, "adapter_name")?.str()?.extract()?;
    let mut details = connection_details(&adapter, &text_settings(&config)?);
    let files: Vec<String> = local_database_files(&project.adapter, &config)?;
    if let Some(host) = details.host.as_mut().filter(|host| files.contains(host)) {
        *host = canonical_file(host);
    }
    if field(&project.adapter, "supports_session_warehouse")?.is_truthy()? {
        let inputs = WarehouseInputs {
            discovered_inputs: &project.discovered,
            selected_target,
        };
        details.warehouses = effective_warehouses(inputs, config.as_any())?;
        details.names = published_warehouse_names(inputs)?;
    }
    let details = serde_json::to_value(details)
        .map_err(|error| pyo3::exceptions::PyValueError::new_err(error.to_string()))?;
    input.documents.insert(CONNECTION_DOCUMENT.into(), details);
    Ok(input)
}

/// The one spelling of a local database file the scheduler serialises runs by: absolute, with links resolved. A file or folders not created yet are named within the nearest folder that exists, resolved; a path with no such folder stays as configured.
fn canonical_file(file: &str) -> String {
    let mut missing: Vec<&std::ffi::OsStr> = Vec::new();
    let mut current: &Path = Path::new(file);
    loop {
        if let Ok(folder) = std::fs::canonicalize(current) {
            let resolved = missing
                .iter()
                .rev()
                .fold(folder, |path, name| path.join(name));
            let text: String = resolved.to_string_lossy().into_owned();
            return match text.strip_prefix(VERBATIM_PREFIX) {
                Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
                _ => text,
            };
        }
        let (Some(parent), Some(name)) = (current.parent(), current.file_name()) else {
            return file.to_owned();
        };
        missing.push(name);
        current = parent;
    }
}
