use crate::server_config::constants::CONTROL_URL_FILE_SUFFIX;
use std::path::PathBuf;

/// The file `variable` with `_FILE` names, holding the control database URL.
pub fn control_url_file(variable: &str) -> Option<PathBuf> {
    std::env::var_os(format!("{variable}{CONTROL_URL_FILE_SUFFIX}")).map(PathBuf::from)
}
