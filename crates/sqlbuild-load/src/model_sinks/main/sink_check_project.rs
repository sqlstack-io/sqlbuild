//! The SQLLoad project a model sink is checked and planned as, and the sessions it reads and writes through, none of which opens.

use std::collections::BTreeMap;

use sqlload::adapters::session::models::SessionConnection;

use crate::model_sinks::_helpers::destination_problem::{connection_problem, destination_problem};
use crate::model_sinks::_helpers::session_source::{sink_message, unopened_sessions};
use crate::model_sinks::main::duckdb_destination::duckdb_destination;
use crate::model_sinks::main::sink_project::sink_project;
use crate::model_sinks::models::ModelSinkDeclaration;

/// `sink`'s project text on its target with `connections`, the project's source connections, and its sessions: the model's warehouse and any DuckDB or MotherDuck connection it writes into, each never opened; else why that connection can't take it, as SQLLoad's message names the sink.
pub fn sink_check_project(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<(String, BTreeMap<String, SessionConnection>), String> {
    let destination: Option<(String, bool)> = duckdb_destination(connections, sink);
    if let Some(problem) = destination.as_ref().and_then(|(name, motherduck)| {
        connection_problem(connections, name)
            .or_else(|| destination_problem(connections, sink, (name, *motherduck)))
    }) {
        return Err(sink_message(sink, &problem));
    }
    let text: String = sink_project(connections, sink, &format!("SELECT * FROM {}", sink.model))?;
    Ok((text, unopened_sessions(sink, destination)))
}
