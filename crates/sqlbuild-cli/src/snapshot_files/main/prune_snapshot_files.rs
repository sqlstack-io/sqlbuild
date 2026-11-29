//! Remove a location's copies outside the kept snapshots, then every content no copy lists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use uuid::Uuid;

use crate::snapshot_files::_helpers::layout::{blobs_dir, location_dir, snapshots_root};
use crate::snapshot_files::constants::{
    BLOBS_DIRECTORY, MANIFEST_EXTENSION, UNFINISHED_PREFIX, UNFINISHED_SECONDS,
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
        let name: String = entry.file_name().to_string_lossy().into_owned();
        let snapshot: Option<Uuid> = name
            .strip_suffix(&format!(".{MANIFEST_EXTENSION}"))
            .unwrap_or(&name)
            .parse()
            .ok();
        let stale: bool = match snapshot {
            Some(snapshot) => !kept.contains(&snapshot),
            None => name.starts_with(UNFINISHED_PREFIX) && abandoned(&entry.path()),
        };
        if stale {
            remove(&entry.path())?;
        }
    }
    let listed: BTreeSet<String> = listed_contents(project_dir)?;
    for entry in std::fs::read_dir(blobs_dir(project_dir))?.flatten() {
        let name: String = entry.file_name().to_string_lossy().into_owned();
        let stale: bool = if name.starts_with(UNFINISHED_PREFIX) {
            abandoned(&entry.path())
        } else {
            !listed.contains(&name)
        };
        if stale {
            remove(&entry.path())?;
        }
    }
    Ok(())
}

/// Every digest a manifest of any location lists.
fn listed_contents(project_dir: &Path) -> std::io::Result<BTreeSet<String>> {
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for location in std::fs::read_dir(snapshots_root(project_dir))?.flatten() {
        if location.file_name() == BLOBS_DIRECTORY || !location.path().is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(location.path())?.flatten() {
            if entry.path().extension().is_some_and(|extension| extension == MANIFEST_EXTENSION) {
                let text: String = std::fs::read_to_string(entry.path())?;
                listed.extend(text.lines().map(str::to_owned));
            }
        }
    }
    Ok(listed)
}

/// Whether an unfinished copy or content was last touched long enough ago that no publication still writes it.
fn abandoned(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age >= Duration::from_secs(UNFINISHED_SECONDS))
}

/// A content, a manifest or a copy; one that is already gone is not an error.
fn remove(path: &Path) -> std::io::Result<()> {
    let removed = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match removed {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
