//! Load the chosen env file; its values win over the inherited environment for the keys it sets.

use std::path::Path;

use sqlbuild_core::process_environment::main::env_file_marker::env_file_marker;
use sqlbuild_core::process_environment::main::passed_down_env_file_marker::passed_down_env_file_marker;

use crate::env_file::_helpers::choice::env_file_choice;
use crate::env_file::_helpers::overlay::{marker_for, overlay_with_marker, taken_variables};
use crate::env_file::models::EnvFileLoad;
use dagnet_project::env_file::errors::EnvFileError;
use dagnet_project::env_file::main::chosen_pairs::chosen_pairs;

/// The overlay giving every process the env file's variables; `None` without a valid project.
pub fn load_env_file(
    project_dir: &Path,
    target: Option<&str>,
) -> Result<Option<EnvFileLoad>, EnvFileError> {
    let Some(choice) = env_file_choice(project_dir, target) else {
        return Ok(None);
    };
    let mut previous: Vec<String> = env_file_marker()
        .map(|marker| marker.names)
        .unwrap_or_default();
    for name in passed_down_env_file_marker()
        .map(|marker| marker.names)
        .unwrap_or_default()
    {
        if !previous.contains(&name) {
            previous.push(name);
        }
    }
    let (pairs, warning) = chosen_pairs(&choice)?;
    let loaded: bool = pairs.is_some();
    let (set, names, differing) = taken_variables(pairs.unwrap_or_default());
    let marker = marker_for((project_dir, target), &choice, (loaded, names, differing));
    let overlay = overlay_with_marker(set, previous, &marker);
    Ok(Some(EnvFileLoad {
        choice,
        overlay,
        marker,
        warning,
    }))
}
