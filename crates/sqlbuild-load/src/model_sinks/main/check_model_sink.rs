//! Check a model sink's target, table keys and model warehouse as SQLLoad reads them, without connecting anywhere.

use sqlload::loader::main::resolved_destinations::resolved_destinations;
use sqlload::loader::models::ResolvedDestination;
use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::model_sinks::_helpers::session_source::{sink_message, unopened_session};
use crate::model_sinks::main::sink_project::sink_project;
use crate::model_sinks::models::ModelSinkDeclaration;

/// Where `sink` delivers, as SQLLoad resolves its table or folder, when SQLLoad accepts it on its target with `connections`, the project's source connections, reading the model through its warehouse's session; else SQLLoad's message.
pub fn check_model_sink(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<Vec<ResolvedDestination>, String> {
    let text: String = sink_project(connections, sink, &format!("SELECT * FROM {}", sink.model))?;
    let project = match parse_python_project(&text, &|_| None, (&[], unopened_session(sink))) {
        Ok(project) => project,
        Err(ProjectError::Syntax(message)) => return Err(sink_message(sink, &message)),
        Err(ProjectError::Invalid(problems)) => {
            return Err(sink_message(sink, &problems.join("\n")));
        }
        Err(error) => return Err(sink_message(sink, &error.to_string())),
    };
    resolved_destinations(&project).map_err(|message| sink_message(sink, &message))
}
