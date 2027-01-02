//! Check a model sink's target, table keys and model warehouse as SQLLoad reads them, without connecting anywhere.

use sqlload::loader::main::resolved_destinations::resolved_destinations;
use sqlload::loader::models::ResolvedDestination;
use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::model_sinks::_helpers::session_source::sink_message;
use crate::model_sinks::_helpers::strategy_problem::strategy_problem;
use crate::model_sinks::main::sink_check_project::sink_check_project;
use crate::model_sinks::models::ModelSinkDeclaration;

/// Where `sink` delivers, as SQLLoad resolves its table or folder, when SQLLoad accepts it, and its entry chooses a write_strategy, on its target with `connections`, the project's source connections, reading the model through its warehouse's session and writing a DuckDB or MotherDuck connection through a session of its name; else SQLLoad's message, including one about that connection's keys, or why that session can't write it.
pub fn check_model_sink(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<Vec<ResolvedDestination>, String> {
    let (text, sessions) = sink_check_project(connections, sink)?;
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
