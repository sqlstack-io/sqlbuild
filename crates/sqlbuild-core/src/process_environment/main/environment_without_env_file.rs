//! This process's environment as it was before any env file loaded.

use std::ffi::OsString;

use crate::process_environment::_helpers::overlay::current;
use crate::process_environment::constants::ENV_FILE_MARKER_VARIABLE;
use crate::process_environment::main::env_file_marker::env_file_marker;
use crate::process_environment::main::environment_vars_os::environment_vars_os;
use crate::process_environment::main::passed_down_env_file_marker::passed_down_env_file_marker;

/// The effective environment without the marker or an env file's values, so a child loads the file afresh.
///
/// A variable this process's own load replaced goes back to the value the process inherited, so a child that
/// loads the file again can say when the two differ; one a parent's load passed down is left out.
#[must_use]
pub fn environment_without_env_file() -> Vec<(OsString, OsString)> {
    let mut taken: Vec<String> = env_file_marker()
        .map(|marker| marker.names)
        .unwrap_or_default();
    let passed_down: Vec<String> = passed_down_env_file_marker()
        .map(|marker| marker.names)
        .unwrap_or_default();
    taken.extend(passed_down.iter().cloned());
    let own: Vec<OsString> = current().set.into_iter().map(|(name, _)| name).collect();
    let mut variables: Vec<(OsString, OsString)> = Vec::new();
    for (name, value) in environment_vars_os() {
        if name == ENV_FILE_MARKER_VARIABLE {
            continue;
        }
        let from_file: bool = name
            .to_str()
            .is_some_and(|name| taken.iter().any(|taken| taken == name));
        if !from_file {
            variables.push((name, value));
        } else if own.contains(&name)
            && !name
                .to_str()
                .is_some_and(|name| passed_down.iter().any(|passed| passed == name))
            && let Some(inherited) = std::env::var_os(&name)
        {
            variables.push((name, inherited));
        }
    }
    variables
}
