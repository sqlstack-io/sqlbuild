//! The `env_file` the project and the selected target set.

use std::path::Path;

use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

use crate::project::main::load_project_config::load_project_config;
use crate::project::main::project_config_paths::project_config_paths;
use crate::project::models::Built;
use dagnet_discovery::models::ConfigValue;
use dagnet_project::env_file::main::choice::choice;
use dagnet_project::env_file::models::{ChoiceSource, EnvFileChoice};

fn field<'a>(built: &'a Built, name: &str) -> Option<&'a Built> {
    match built {
        Built::Object(_, fields) => fields
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value),
        Built::Dict(entries) => entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value),
        _ => None,
    }
}

fn text(built: Option<&Built>) -> Option<String> {
    match built {
        Some(Built::Value(ConfigValue::String(text))) => Some(text.clone()),
        _ => None,
    }
}

/// The selected target's `env_file`, else the project's, with where it was set.
pub(crate) fn configured_source(
    project: &Built,
    (project_dir, target): (&Path, Option<&str>),
) -> ChoiceSource {
    let from_target: Option<String> = target.and_then(|name| {
        text(
            field(project, "targets")
                .and_then(|targets| field(targets, name))
                .and_then(|config| field(config, "env_file")),
        )
    });
    if from_target.is_some() {
        return ChoiceSource {
            text: from_target,
            target: target.map(str::to_owned),
            project_dir: project_dir.to_path_buf(),
        };
    }
    ChoiceSource {
        text: text(field(project, "env_file")),
        target: None,
        project_dir: project_dir.to_path_buf(),
    }
}

/// Every non-empty `env_file` the project and its targets set, as written.
pub(crate) fn named_texts(project: &Built) -> Vec<String> {
    let targets: Vec<&Built> = match field(project, "targets") {
        Some(Built::Dict(entries)) => entries.iter().map(|(_, target)| target).collect(),
        _ => Vec::new(),
    };
    std::iter::once(project)
        .chain(targets)
        .filter_map(|config| text(field(config, "env_file")))
        .filter(|written| !written.is_empty())
        .collect()
}

/// The chosen env file, `None` without a valid `sqlbuild_project.toml`, which the command itself reports.
pub(crate) fn env_file_choice(project_dir: &Path, target: Option<&str>) -> Option<EnvFileChoice> {
    let paths = project_config_paths(project_dir);
    if !paths.project.is_file() {
        return None;
    }
    match load_project_config(&paths) {
        Ok(project) => Some(choice(
            configured_source(&project, (project_dir, target)),
            PROJECT_CONFIG_FILENAME,
        )),
        Err(_invalid) => None,
    }
}
