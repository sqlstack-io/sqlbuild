//! The file setting a target's merged connection takes one key from, and its authored value.

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_config::effective::main::connection_key_source::connection_key_source;
use sqlbuild_config::effective::models::ConnectionSource;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

use crate::contracts::_helpers::connection_layers::connection_layers;
use crate::contracts::_helpers::effective_config::key;

/// `<file> [<table>] <key>` for the layer whose value the writer connection keeps, such as
/// `sqlbuild_project.toml [connections.warehouse] warehouse`, and the unexpanded value; `None`
/// when no layer sets `name`.
pub fn connection_setting_source<'py>(
    configs: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (target_name, target_config): (&str, &Bound<'py, PyAny>),
    name: &str,
) -> PyResult<Option<(String, Bound<'py, PyAny>)>> {
    let py: Python<'py> = configs.0.py();
    let (layers, _) = connection_layers(configs, target_config, false)?;
    let wanted = key(PyString::new(py, name).as_any())?;
    Ok(
        connection_key_source(&layers, &wanted).map(|(source, value)| {
            let table: String = match source {
                ConnectionSource::Project => format!("{PROJECT_CONFIG_FILENAME} [connection]"),
                ConnectionSource::ProjectNamed(connection) => {
                    format!(
                        "{PROJECT_CONFIG_FILENAME} [connections.{}]",
                        connection.text()
                    )
                }
                ConnectionSource::LocalNamed(connection) => {
                    format!(
                        "{LOCAL_CONFIG_FILENAME} [connections.{}]",
                        connection.text()
                    )
                }
                ConnectionSource::Target => format!("[targets.{target_name}.connection]"),
                ConnectionSource::Local => format!("{LOCAL_CONFIG_FILENAME} [connection]"),
            };
            (format!("{table} {name}"), value.clone())
        }),
    )
}
