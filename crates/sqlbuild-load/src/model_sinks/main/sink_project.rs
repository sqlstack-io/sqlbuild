//! The SQLLoad project a model sink is checked and delivered as.

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::model_sinks::_helpers::session_source::session_source;
use crate::model_sinks::constants::{CONNECTIONS, DEFAULT_TARGET, SOURCES, TARGETS};
use crate::model_sinks::main::duckdb_destination::duckdb_destination;
use crate::model_sinks::models::ModelSinkDeclaration;

/// `sink`'s target as SQLLoad's default one, `connections` (the project's source connections, but for a DuckDB or MotherDuck one the target loads into, which it writes through a session of that name) and its model as a session source whose one table is the rows of `sql`, as project text.
pub fn sink_project(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
    sql: &str,
) -> Result<String, String> {
    let mut targets = toml::Table::new();
    targets.insert(
        sink.sink.clone(),
        toml::Value::Table(sink.target_keys.clone()),
    );
    let mut connections: toml::Table = connections.clone();
    if let Some((name, _)) = duckdb_destination(&connections, sink) {
        connections.remove(&name);
    }
    let mut project = toml::Table::new();
    project.insert(DEFAULT_TARGET.to_owned(), sink.sink.clone().into());
    project.insert(
        CONNECTIONS.to_owned(),
        literal_settings(toml::Value::Table(connections)),
    );
    project.insert(
        TARGETS.to_owned(),
        literal_settings(toml::Value::Table(targets)),
    );
    let mut sources = toml::Table::new();
    sources.insert(
        sink.model.clone(),
        toml::Value::Table(session_source(sink, sql)),
    );
    project.insert(SOURCES.to_owned(), toml::Value::Table(sources));
    toml::to_string(&project).map_err(|error| error.to_string())
}
