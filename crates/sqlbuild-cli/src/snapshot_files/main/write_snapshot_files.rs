//! Keep the files a location published as a snapshot, so a member started later on that snapshot compiles them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sqlbuild_cache::project_snapshot::main::text_path::text_path;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_config::env_file::main::named_env_files::named_env_files;
use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::pathlib_path;
use crate::snapshot_files::_helpers::blobs::{place_blob, store_blob};
use crate::snapshot_files::_helpers::layout::{blobs_dir, location_dir, manifest_path};
use crate::snapshot_files::constants::{DEFAULT_ENV_FILE, UNFINISHED_PREFIX};

/// The stamped files a walk records with their contents.
const CONTENT_KINDS: [&str; 2] = ["f", "fl"];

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
    std::fs::create_dir_all(&location)?;
    let unfinished: PathBuf = location.join(format!("{UNFINISHED_PREFIX}{snapshot_id}"));
    if unfinished.exists() {
        std::fs::remove_dir_all(&unfinished)?;
    }
    std::fs::create_dir_all(&unfinished)?;
    let env_files: BTreeSet<PathBuf> = named_env_files(project_dir)
        .into_iter()
        .chain([PathBuf::from(DEFAULT_ENV_FILE)])
        .map(|file| pathlib_path(&project_dir.join(file)))
        .collect();
    let mut digests: BTreeSet<String> = BTreeSet::new();
    for stamp in stamps
        .iter()
        .filter(|stamp| CONTENT_KINDS.contains(&stamp.kind))
    {
        let relative: PathBuf = text_path(&stamp.relative_path);
        if env_files.contains(&pathlib_path(&project_dir.join(&relative))) {
            continue;
        }
        let Ok(bytes) = std::fs::read(project_dir.join(&relative)) else {
            continue;
        };
        let digest: String = store_blob(&blobs, &bytes)?;
        place_blob(&blobs.join(&digest), &bytes, &unfinished.join(&relative))?;
        digests.insert(digest);
    }
    let listed: String = digests.into_iter().map(|digest| digest + "\n").collect();
    std::fs::write(manifest_path(&location, snapshot_id), listed)?;
    std::fs::rename(&unfinished, &copy)
}
