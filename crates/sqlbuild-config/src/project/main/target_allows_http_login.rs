//! Read a target's plain-HTTP sign-in consent from `sqlbuild_project.toml`.

use crate::project::errors::LoadFailure;
use crate::project::models::ConfigPaths;

/// Whether `[targets.<target>.control] allow_http_login` is `true`; `false` when the target or the key is absent.
pub fn target_allows_http_login(paths: &ConfigPaths, target: &str) -> Result<bool, LoadFailure> {
    crate::project::_helpers::documents::target_allows_http_login(paths, target)
}
