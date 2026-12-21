//! Check a model sink's target, table keys and model warehouse as SQLLoad reads them, without connecting anywhere.

use sqlload::loader::main::resolved_destinations::resolved_destinations;
use sqlload::loader::models::ResolvedDestination;
use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::model_sinks::_helpers::destination_problem::{connection_problem, destination_problem};
use crate::model_sinks::_helpers::session_source::{sink_message, unopened_sessions};
use crate::model_sinks::_helpers::strategy_problem::strategy_problem;
use crate::model_sinks::main::duckdb_destination::duckdb_destination;
use crate::model_sinks::main::sink_project::sink_project;
use crate::model_sinks::models::ModelSinkDeclaration;

/// Where `sink` delivers, as SQLLoad resolves its table or folder, when SQLLoad accepts it, and its entry chooses a write_strategy, on its target with `connections`, the project's source connections, reading the model through its warehouse's session and writing a DuckDB or MotherDuck connection through a session of its name; else SQLLoad's message, including one about that connection's keys, or why that session can't write it.
pub fn check_model_sink(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<Vec<ResolvedDestination>, String> {
    let destination: Option<(String, bool)> = duckdb_destination(connections, sink);
    if let Some(problem) = destination.as_ref().and_then(|(name, motherduck)| {
        connection_problem(connections, name)
            .or_else(|| destination_problem(connections, sink, (name, *motherduck)))
    }) {
        return Err(sink_message(sink, &problem));
    }
    let text: String = sink_project(connections, sink, &format!("SELECT * FROM {}", sink.model))?;
    let sessions = unopened_sessions(sink, destination);
    let project = match parse_python_project(&text, &|_| None, (&[], sessions)) {
        Ok(project) => project,
        Err(ProjectError::Syntax(message)) => return Err(sink_message(sink, &message)),
        Err(ProjectError::Invalid(problems)) => {
            return Err(sink_message(sink, &problems.join("\n")));
        }
        Err(error) => return Err(sink_message(sink, &error.to_string())),
    };
    let places = resolved_destinations(&project).map_err(|message| sink_message(sink, &message))?;
    match strategy_problem(&project, sink, &places) {
        Some(problem) => Err(sink_message(sink, &problem)),
        None => Ok(places),
    }
}
