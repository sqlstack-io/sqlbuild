//! Leave a location's local database files out of the files it watches and keeps.

use std::path::{Path, PathBuf};

use sqlbuild_cache::project_snapshot::models::PathStamp;

/// `stamps` without the files of `local_files`, which a worker reads from the location's project, never from a copy.
#[must_use]
pub fn without_location_databases(
    mut stamps: Vec<PathStamp>,
    root: &Path,
    local_files: &[PathBuf],
) -> Vec<PathStamp> {
    stamps.retain(|stamp| !local_files.contains(&root.join(&stamp.relative_path)));
    stamps
}
