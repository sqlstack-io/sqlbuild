//! Read source connections into SQLLoad's connection types, with SQLLoad's own checks and messages.

use std::collections::BTreeMap;

use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_project::parse_project;
use sqlload::project::models::ConnectionConfig;

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::source_connections::main::templated_problems::templated_problems;
use crate::source_connections::constants::CONNECTIONS;
use crate::source_connections::models::TemplatedSetting;

/// Each of `connections` as SQLLoad's connection of its `kind`, every string taken literally, or SQLLoad's message. Problems with a `templated` setting whose value wasn't known are left for connect time, and those with one whose value was name its template; when only the former fail, no connections are read.
pub fn source_connections(
    connections: toml::Table,
    templated: &[TemplatedSetting],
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
        Err(ProjectError::Invalid(problems)) => {
            let problems: Vec<String> = templated_problems(problems, templated);
            match problems.is_empty() {
                true => Ok(BTreeMap::new()),
                false => Err(ProjectError::Invalid(problems).to_string()),
            }
        }
        Err(error) => Err(error.to_string()),
    }
}
