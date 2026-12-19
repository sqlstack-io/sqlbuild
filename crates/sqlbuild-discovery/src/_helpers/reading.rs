//! The discovery failure for a project path that is not valid UTF-8.

use crate::models::{DiscoveryFailure, FailureKind};
use dagnet_discovery::tree::models::{ProjectRoot, ProjectTree};

/// `D016` for a file discovery reads whose path holds a name that is not valid UTF-8.
pub(crate) fn undecodable_path_failure(
    root: &ProjectRoot,
    tree: &ProjectTree,
    relative_path: &str,
) -> Option<DiscoveryFailure> {
    tree.is_undecodable(relative_path).then(|| {
        DiscoveryFailure::new(
            FailureKind::ProjectPath,
            format!(
                "Project path {} is not valid UTF-8; rename it so SQLBuild can read it",
                root.display_path(relative_path)
            ),
        )
    })
}
