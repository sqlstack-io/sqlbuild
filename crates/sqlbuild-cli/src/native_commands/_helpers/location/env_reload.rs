//! A location re-reads its env file before each compile, plan preview and republish, so a rotated secret takes effect.

use sqlbuild_core::process_environment::main::project_relative_path::project_relative_path;
use std::ffi::OsString;
use std::path::Path;

use sqlbuild_config::env_file::main::load_env_file::load_env_file;
use sqlbuild_core::process_environment::constants::ENV_FILE_MARKER_VARIABLE;
use sqlbuild_core::process_environment::main::env_file_marker::env_file_marker;
use sqlbuild_core::process_environment::main::env_file_read_line::env_file_read_line;
use sqlbuild_core::process_environment::main::environment_vars_os::environment_vars_os;
use sqlbuild_core::process_environment::main::install_environment_overlay::install_environment_overlay;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::location_warning;
use crate::native_commands::models::LocationServe;
use dagnet_commands::argv::models::Stream;

/// Between the parts of a ready card value.
const SEPARATOR: &str = " \u{b7} ";

/// The environment this process and the children it starts see, the marker aside, sorted.
pub(crate) fn effective_environment() -> Vec<(OsString, OsString)> {
    let mut variables: Vec<(OsString, OsString)> = environment_vars_os()
        .into_iter()
        .filter(|(name, _)| name != ENV_FILE_MARKER_VARIABLE)
        .collect();
    variables.sort();
    variables
}

/// Re-read the env file, keeping the last good read with a warning; an interpreter compares `effective_environment` with the one it started with.
pub(crate) fn reload_env_file(options: &LocationServe) {
    let root = options
        .checkout
        .as_ref()
        .map_or(&options.project_dir, |checkout| &checkout.state_dir);
    match load_env_file(root, Some(&options.target)) {
        Ok(Some(load)) => {
            let before: Vec<(OsString, OsString)> = effective_environment();
            let differing_before: Vec<String> = env_file_marker()
                .map(|marker| marker.differing)
                .unwrap_or_default();
            let lines: Vec<String> = load.differing_lines();
            let differing_changed: bool = load.marker.differing != differing_before;
            install_environment_overlay(load.overlay);
            let changed: bool = effective_environment() != before;
            if changed || differing_changed {
                for line in lines {
                    drop(write_output(&[(Stream::Stderr, &format!("{line}\n"))]));
                }
            }
            if changed && let Some(line) = env_file_read_line() {
                drop(write_output(&[(Stream::Stderr, &line)]));
            }
        }
        Ok(None) => {}
        Err(error) => {
            location_warning(
                "env file not reloaded",
                format!("{}; runs fail until it is fixed", error.message()),
            );
        }
    }
}

/// The ready card's env file row: the file, how many variables it set, and how to reload it.
pub(crate) fn env_file_summary(project: &Path) -> Option<String> {
    let marker = env_file_marker()?;
    let Some(path) = marker.path else {
        return Some("off (env_file = \"\")".to_owned());
    };
    let shown: String = project_relative_path(project, Path::new(&path));
    if !marker.loaded {
        return Some(format!(
            "{shown} not found{SEPARATOR}create it, then press r to load it"
        ));
    }
    let count: usize = marker.names.len();
    let mut text: String = format!(
        "{shown}{SEPARATOR}{count} variable{}",
        if count == 1 { "" } else { "s" }
    );
    if !marker.differing.is_empty() {
        text.push_str(&format!(
            " (used over the environment's value for {})",
            marker.differing.join(", ")
        ));
    }
    text.push_str(&format!("{SEPARATOR}edit it, then press r to reload"));
    Some(text)
}
