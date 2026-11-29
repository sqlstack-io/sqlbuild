//! Remove a location's copies outside the kept snapshots, then every content no copy lists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::_helpers::layout::{blobs_dir, location_dir};
use crate::snapshot_files::_helpers::pruning::{
    listed_contents, remove, stale_content, stale_entry,
};

/// Keep only the copies of `kept` for `location_id`; contents another location's copy lists stay.
pub fn prune_snapshot_files(
    project_dir: &Path,
    location_id: Uuid,
    kept: &BTreeSet<Uuid>,
) -> std::io::Result<()> {
    let location: PathBuf = location_dir(project_dir, location_id);
    if !location.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&location)?.flatten() {
        if stale_entry(&entry.path(), kept)? {
            remove(&entry.path())?;
        }
    }
    let listed: BTreeSet<String> = listed_contents(project_dir)?;
    for entry in std::fs::read_dir(blobs_dir(project_dir))?.flatten() {
        if stale_content(&entry.path(), &listed)? {
            remove(&entry.path())?;
        }
    }
    Ok(())
}
