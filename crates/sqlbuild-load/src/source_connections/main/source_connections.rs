//! Read source connections into SQLLoad's connection types, with SQLLoad's own checks and messages.

use std::collections::BTreeMap;

use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_project::parse_project;
use sqlload::project::models::ConnectionConfig;

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::source_connections::constants::CONNECTIONS;

/// Each of `connections` as SQLLoad's connection of its `kind`, every string taken literally, or SQLLoad's message.
pub fn source_connections(
    connections: toml::Table,
) -> Result<BTreeMap<String, ConnectionConfig>, String> {
    let mut project = toml::Table::new();
    project.insert(
        CONNECTIONS.to_owned(),
        literal_settings(toml::Value::Table(connections)),
    );
    let text: String = toml::to_string(&project).map_err(|error| error.to_string())?;
    match parse_project(&text, &|_| None) {
        Ok(project) => {
            for (name, connection) in &project.connections {
                if matches!(connection, ConnectionConfig::Odbc { .. }) {
                    return Err(format!(
                        "SQLBuild does not support ODBC source connection '{name}'. Use a supported source kind."
                    ));
                }
            }
            Ok(project.connections)
        }
        Err(ProjectError::Syntax(message)) => Err(message),
        Err(error) => Err(error.to_string()),
    }
}
