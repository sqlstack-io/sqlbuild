//! Keep the files a location published as a snapshot, so a member started later on that snapshot compiles them.

use std::path::{Path, PathBuf};

use sqlbuild_cache::project_snapshot::models::PathStamp;
use uuid::Uuid;

use crate::snapshot_files::_helpers::copying::{
    copy_files, env_files, unfinished_copy, write_manifest,
};
use crate::snapshot_files::_helpers::layout::{blobs_dir, location_dir};

/// Copy each stamped file except env files into the location's copy of `snapshot_id`; the copy appears whole or not at all, and an existing one stays.
pub fn write_snapshot_files(
    project_dir: &Path,
    (location_id, snapshot_id): (Uuid, Uuid),
    stamps: &[PathStamp],
) -> std::io::Result<()> {
    let location: PathBuf = location_dir(project_dir, location_id);
    let copy: PathBuf = location.join(snapshot_id.to_string());
    if copy.exists() {
        return Ok(());
    }
    let blobs: PathBuf = blobs_dir(project_dir);
    std::fs::create_dir_all(&blobs)?;
    let unfinished: PathBuf = unfinished_copy(&location, snapshot_id)?;
    let skipped = env_files(project_dir);
    let written = copy_files(project_dir, (&unfinished, &blobs), stamps, &skipped)
        .and_then(|names| write_manifest(&location, snapshot_id, names));
    if let Err(error) = written {
        drop(std::fs::remove_dir_all(&unfinished));
        return Err(error);
    }
    std::fs::rename(&unfinished, &copy)
}
