//! Which env file a command loads, what it took from it, and why it could not.

use dagnet_project::env_file::models::EnvFileChoice;

use dagnet_project::debug_report::models::EnvFileMarker;
use sqlbuild_core::process_environment::models::EnvironmentOverlay;

/// What loading the chosen env file gives every process this command starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvFileLoad {
    pub choice: EnvFileChoice,
    pub overlay: EnvironmentOverlay,
    pub marker: EnvFileMarker,
    /// Set when the file is readable by its group or others.
    pub warning: Option<String>,
}

impl EnvFileLoad {
    /// One line per variable whose inherited value the file's replaced, naming the variable, never a value.
    #[must_use]
    pub fn differing_lines(&self) -> Vec<String> {
        self.marker
            .differing
            .iter()
            .map(|name| format!("{name}: env_file value used; the environment's differs"))
            .collect()
    }
}
