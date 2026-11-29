//! What a prune removes: stale entries of one location and contents no manifest lists.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use uuid::Uuid;

use crate::snapshot_files::_helpers::layout::snapshots_root;
use crate::snapshot_files::constants::{
    BLOBS_DIRECTORY, MANIFEST_EXTENSION, UNFINISHED_PREFIX, UNFINISHED_SECONDS,
};

/// Whether a location's entry, a copy, its manifest or an unfinished copy, goes: a snapshot outside `kept`, or an unfinished copy no publication still writes.
pub(crate) fn stale_entry(path: &Path, kept: &BTreeSet<Uuid>) -> std::io::Result<bool> {
    let name: String = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem: &str = name
        .strip_suffix(&format!(".{MANIFEST_EXTENSION}"))
        .unwrap_or(&name);
    match stem.parse::<Uuid>() {
        Ok(snapshot) => Ok(!kept.contains(&snapshot)),
        Err(_) if name.starts_with(UNFINISHED_PREFIX) => abandoned(path),
        Err(_) => Ok(false),
    }
}

/// Whether a content goes: an abandoned unfinished one, or one no manifest lists.
pub(crate) fn stale_content(path: &Path, listed: &BTreeSet<String>) -> std::io::Result<bool> {
    let name: String = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.starts_with(UNFINISHED_PREFIX) {
        return abandoned(path);
    }
    Ok(!listed.contains(&name))
}

/// Every digest a manifest of any location lists.
pub(crate) fn listed_contents(project_dir: &Path) -> std::io::Result<BTreeSet<String>> {
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for location in std::fs::read_dir(snapshots_root(project_dir))?.flatten() {
        if location.file_name() == BLOBS_DIRECTORY || !location.path().is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(location.path())?.flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|extension| extension == MANIFEST_EXTENSION)
            {
                let text: String = std::fs::read_to_string(entry.path())?;
                listed.extend(text.lines().map(str::to_owned));
            }
        }
    }
    Ok(listed)
}

/// A content, a manifest or a copy; one that is already gone is not an error.
pub(crate) fn remove(path: &Path) -> std::io::Result<()> {
    let removed = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match removed {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// Whether an unfinished entry was last touched long enough ago that no publication still writes it; one already gone, or touched in the future, is not.
fn abandoned(path: &Path) -> std::io::Result<bool> {
    let modified = match std::fs::symlink_metadata(path).and_then(|metadata| metadata.modified()) {
        Ok(modified) => modified,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    match modified.elapsed() {
        Ok(age) => Ok(age >= Duration::from_secs(UNFINISHED_SECONDS)),
        Err(_) => Ok(false),
    }
}
