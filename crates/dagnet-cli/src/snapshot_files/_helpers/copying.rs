//! The phases of writing one snapshot's copy: an empty unfinished folder, its files, and its manifest.

use std::collections::BTreeSet;
use std::fs::Permissions;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::_helpers::blobs::{place_blob, store_blob};
use crate::snapshot_files::_helpers::layout::manifest_path;
use crate::snapshot_files::constants::UNFINISHED_PREFIX;

/// An empty unfinished folder for the copy of `snapshot_id`, replacing one an interrupted write left.
pub(crate) fn unfinished_copy(location: &Path, snapshot_id: Uuid) -> std::io::Result<PathBuf> {
    let unfinished: PathBuf = location.join(format!("{UNFINISHED_PREFIX}{snapshot_id}"));
    if unfinished.exists() {
        std::fs::remove_dir_all(&unfinished)?;
    }
    std::fs::create_dir_all(&unfinished)?;
    Ok(unfinished)
}

/// Place each selected file into `copy` and return the contents they use; a file removed since the walk is left out, and one changed since it fails the copy, which would otherwise hold content the snapshot never compiled.
pub(crate) fn copy_files<T>(
    project_dir: &Path,
    (copy, blobs): (&Path, &Path),
    files: impl IntoIterator<Item = (PathBuf, T)>,
    unchanged: impl Fn(&Path, T) -> bool,
) -> std::io::Result<BTreeSet<String>> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (relative, stamp) in files {
        let source: PathBuf = project_dir.join(&relative);
        let bytes: Vec<u8> = match std::fs::read(&source) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if !unchanged(&source, stamp) {
            return Err(std::io::Error::other(format!(
                "{} changed while the snapshot was compiled",
                relative.display()
            )));
        }
        let permissions: Permissions = std::fs::metadata(&source)?.permissions();
        let name: String = store_blob(blobs, &bytes, &permissions)?;
        place_blob(
            &blobs.join(&name),
            (&bytes, &permissions),
            &copy.join(&relative),
        )?;
        names.insert(name);
    }
    Ok(names)
}

/// List the contents a copy uses beside it, so pruning keeps them while the copy stays.
pub(crate) fn write_manifest(
    location: &Path,
    snapshot_id: Uuid,
    names: BTreeSet<String>,
) -> std::io::Result<()> {
    let listed: String = names.into_iter().map(|name| name + "\n").collect();
    std::fs::write(manifest_path(location, snapshot_id), listed)
}
