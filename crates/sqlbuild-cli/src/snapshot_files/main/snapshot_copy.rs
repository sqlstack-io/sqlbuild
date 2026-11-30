//! Find the finished copy a worker for an older snapshot starts from.

use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::_helpers::layout::location_dir;

/// The location's finished copy of `snapshot_id`, or none when it was never written or was pruned.
pub fn snapshot_copy(
    project_dir: &Path,
    (location_id, snapshot_id): (Uuid, Uuid),
) -> Option<PathBuf> {
    Some(location_dir(project_dir, location_id).join(snapshot_id.to_string()))
        .filter(|copy| copy.is_dir())
}
