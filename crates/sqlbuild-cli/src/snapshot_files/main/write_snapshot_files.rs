//! Choose the files to publish, omitting the project’s environment files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::snapshot_files::constants::{CONTENT_KINDS, DEFAULT_ENV_FILE, SNAPSHOT_FILES_DIRECTORY};
use dagnet_cli::snapshot_files::main::write_snapshot_files::write_snapshot_files as publish;
use sqlbuild_cache::project_snapshot::main::stamp_unchanged::stamp_unchanged;
use sqlbuild_cache::project_snapshot::main::text_path::text_path;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_config::env_file::main::named_env_files::named_env_files;
use uuid::Uuid;

/// Copy each stamped file except env files into the location's copy of `snapshot_id`; the copy appears whole or not at all, and an existing one stays.
pub fn write_snapshot_files(
    project_dir: &Path,
    (location_id, snapshot_id): (Uuid, Uuid),
    stamps: &[PathStamp],
) -> std::io::Result<()> {
    let skipped = std::cell::LazyCell::new(|| env_files(project_dir));
    let files = stamps
        .iter()
        .filter(|stamp| CONTENT_KINDS.contains(&stamp.kind))
        .map(|stamp| (text_path(&stamp.relative_path), stamp))
        .filter(|(relative, _)| !skipped.contains(&normalized(&project_dir.join(relative))));
    publish(
        (project_dir, &project_dir.join(SNAPSHOT_FILES_DIRECTORY)),
        (location_id, snapshot_id),
        files,
        stamp_unchanged,
    )
}

/// The default env file and every env file the project's configuration names, as full paths.
fn env_files(project_dir: &Path) -> BTreeSet<PathBuf> {
    named_env_files(project_dir)
        .into_iter()
        .chain([PathBuf::from(DEFAULT_ENV_FILE)])
        .map(|file| normalized(&project_dir.join(file)))
        .collect()
}

/// A path with `.` parts and repeated separators dropped, as `pathlib.Path` spells it.
fn normalized(path: &Path) -> PathBuf {
    path.components().collect()
}
