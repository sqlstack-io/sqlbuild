//! Where a `--since` base compile writes the project and the `[git] since_include` paths.

use std::path::{Path, PathBuf};

use crate::git_revisions::models::GitBase;

/// The project directory in `work`, and the repository copy holding it when `included` is set.
#[must_use]
pub fn base_tree(base: &GitBase, work: &Path, included: &[String]) -> (PathBuf, Option<PathBuf>) {
    if included.is_empty() {
        return (work.join("project"), None);
    }
    let repository: PathBuf = work.join("repository");
    let tree: PathBuf = base
        .project_prefix
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(repository.clone(), |path, part| path.join(part));
    (tree, Some(repository))
}
