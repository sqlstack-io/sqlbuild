//! Check a model sink's target and table keys as SQLLoad reads them, without connecting anywhere.

use std::collections::BTreeMap;

use sqlload::project::errors::ProjectError;
use sqlload::project::main::parse_python_project::parse_python_project;
use sqlload::python_sources::models::PythonSource;

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::model_sinks::_helpers::stand_in::{sink_message, stand_in_source};
use crate::model_sinks::constants::{CONNECTIONS, DEFAULT_TARGET, TARGETS};
use crate::model_sinks::models::ModelSinkDeclaration;

/// Nothing when SQLLoad accepts `sink` on its target with `connections`, the project's source connections; else SQLLoad's message.
pub fn check_model_sink(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Result<(), String> {
    let mut targets = toml::Table::new();
    targets.insert(
        sink.sink.clone(),
        toml::Value::Table(sink.target_keys.clone()),
    );
    let mut project = toml::Table::new();
    project.insert(DEFAULT_TARGET.to_owned(), sink.sink.clone().into());
    project.insert(
        CONNECTIONS.to_owned(),
        literal_settings(toml::Value::Table(connections.clone())),
    );
    project.insert(
        TARGETS.to_owned(),
        literal_settings(toml::Value::Table(targets)),
    );
    let text: String = toml::to_string(&project).map_err(|error| error.to_string())?;
    let source: PythonSource = stand_in_source(sink)?;
    match parse_python_project(&text, &|_| None, (&[source], BTreeMap::new())) {
        Ok(_) => Ok(()),
        Err(ProjectError::Syntax(message)) => Err(sink_message(sink, &message)),
        Err(ProjectError::Invalid(problems)) => Err(sink_message(sink, &problems.join("\n"))),
        Err(error) => Err(sink_message(sink, &error.to_string())),
    }
}
