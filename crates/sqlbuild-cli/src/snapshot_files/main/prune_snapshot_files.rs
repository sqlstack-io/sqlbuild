//! Remove a location's copies outside the kept snapshots, then every content no copy lists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::_helpers::layout::{blobs_dir, location_dir};
use crate::snapshot_files::_helpers::pruning::{
    listed_contents, remove, stale_content, stale_entry,
};
use crate::snapshot_files::constants::UNFINISHED_PREFIX;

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
            remove(&unfinished_first(&location, entry.path())?)?;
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

/// A finished copy renamed unfinished before its removal, so one only partly removed is never started from; a later prune removes the rest.
fn unfinished_first(location: &Path, entry: PathBuf) -> std::io::Result<PathBuf> {
    let finished: bool = entry.is_dir()
        && !entry
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(UNFINISHED_PREFIX));
    if !finished {
        return Ok(entry);
    }
    let unfinished: PathBuf = location.join(format!("{UNFINISHED_PREFIX}{}", Uuid::new_v4()));
    match std::fs::rename(&entry, &unfinished) {
        Ok(()) => Ok(unfinished),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(entry),
        Err(error) => Err(error),
    }
}
