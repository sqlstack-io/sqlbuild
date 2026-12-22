//! Which env file this process tree loaded.

use crate::process_environment::_helpers::marker::parsed_marker;
use crate::process_environment::constants::ENV_FILE_MARKER_VARIABLE;
use crate::process_environment::main::environment_var_os::environment_var_os;
use dagnet_project::debug_report::models::EnvFileMarker;

/// The marker in the effective environment, `None` when nothing loaded a file or it is malformed.
#[must_use]
pub fn env_file_marker() -> Option<EnvFileMarker> {
    parsed_marker(environment_var_os(ENV_FILE_MARKER_VARIABLE))
}
