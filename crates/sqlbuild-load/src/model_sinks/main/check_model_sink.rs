//! Check a model sink's target, table keys and model warehouse as SQLLoad reads them, without connecting anywhere.

use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::model_sinks::_helpers::session_source::{sink_message, unopened_session};
use crate::model_sinks::main::sink_project::sink_project;
use crate::model_sinks::models::ModelSinkDeclaration;

/// Nothing when SQLLoad accepts `sink` on its target with `connections`, the project's source connections, reading the model through its warehouse's session; else SQLLoad's message.
pub fn check_model_sink(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<(), String> {
    let text: String = sink_project(connections, sink, &format!("SELECT * FROM {}", sink.model))?;
    match parse_python_project(&text, &|_| None, (&[], unopened_session(sink))) {
        Ok(_) => Ok(()),
        Err(ProjectError::Syntax(message)) => Err(sink_message(sink, &message)),
        Err(ProjectError::Invalid(problems)) => Err(sink_message(sink, &problems.join("\n"))),
        Err(error) => Err(sink_message(sink, &error.to_string())),
    }
}
