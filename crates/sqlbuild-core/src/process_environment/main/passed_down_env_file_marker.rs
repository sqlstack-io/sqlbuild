//! The env file load a parent process passed down.

use crate::process_environment::_helpers::marker::parsed_marker;
use crate::process_environment::constants::ENV_FILE_MARKER_VARIABLE;
use dagnet_project::debug_report::models::EnvFileMarker;

/// The marker this process inherited, whatever it loaded since; `None` when its parent loaded no file.
#[must_use]
pub fn passed_down_env_file_marker() -> Option<EnvFileMarker> {
    parsed_marker(std::env::var_os(ENV_FILE_MARKER_VARIABLE))
}
