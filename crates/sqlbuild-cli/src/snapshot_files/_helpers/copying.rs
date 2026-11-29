//! The phases of writing one snapshot's copy: an empty unfinished folder, its files, and its manifest.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sqlbuild_cache::project_snapshot::main::text_path::text_path;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_config::env_file::main::named_env_files::named_env_files;
use uuid::Uuid;

use crate::snapshot_files::_helpers::blobs::{place_blob, store_blob};
use crate::snapshot_files::_helpers::layout::manifest_path;
use crate::snapshot_files::constants::{CONTENT_KINDS, DEFAULT_ENV_FILE, UNFINISHED_PREFIX};

/// An empty unfinished folder for the copy of `snapshot_id`, replacing one an interrupted write left.
pub(crate) fn unfinished_copy(location: &Path, snapshot_id: Uuid) -> std::io::Result<PathBuf> {
    let unfinished: PathBuf = location.join(format!("{UNFINISHED_PREFIX}{snapshot_id}"));
    if unfinished.exists() {
        std::fs::remove_dir_all(&unfinished)?;
    }
    std::fs::create_dir_all(&unfinished)?;
    Ok(unfinished)
}

/// The default env file and every env file the project's configuration names, as full paths.
pub(crate) fn env_files(project_dir: &Path) -> BTreeSet<PathBuf> {
    named_env_files(project_dir)
        .into_iter()
        .chain([PathBuf::from(DEFAULT_ENV_FILE)])
        .map(|file| normalized(&project_dir.join(file)))
        .collect()
}

/// Place each stamped file except `skipped` into `copy` and return the contents they use; a file removed since the walk is left out.
pub(crate) fn copy_files(
    project_dir: &Path,
    (copy, blobs): (&Path, &Path),
    stamps: &[PathStamp],
    skipped: &BTreeSet<PathBuf>,
) -> std::io::Result<BTreeSet<String>> {
    let mut digests: BTreeSet<String> = BTreeSet::new();
    for stamp in stamps
        .iter()
        .filter(|stamp| CONTENT_KINDS.contains(&stamp.kind))
    {
        let relative: PathBuf = text_path(&stamp.relative_path);
        let source: PathBuf = project_dir.join(&relative);
        if skipped.contains(&normalized(&source)) {
            continue;
        }
        let bytes: Vec<u8> = match std::fs::read(&source) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let digest: String = store_blob(blobs, &bytes)?;
        place_blob(&blobs.join(&digest), &bytes, &copy.join(&relative))?;
        digests.insert(digest);
    }
    Ok(digests)
}

/// List the contents a copy uses beside it, so pruning keeps them while the copy stays.
pub(crate) fn write_manifest(
    location: &Path,
    snapshot_id: Uuid,
    digests: BTreeSet<String>,
) -> std::io::Result<()> {
    let listed: String = digests.into_iter().map(|digest| digest + "\n").collect();
    std::fs::write(manifest_path(location, snapshot_id), listed)
}

/// A path with `.` parts and repeated separators dropped, as `pathlib.Path` spells it.
fn normalized(path: &Path) -> PathBuf {
    path.components().collect()
}
