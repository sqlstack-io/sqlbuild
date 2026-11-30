//! The paths of one location's copies and of the shared contents.

use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::constants::{
    BLOBS_DIRECTORY, MANIFEST_EXTENSION, SNAPSHOT_FILES_DIRECTORY,
};

/// The folder holding every snapshot file copy of the project.
pub(crate) fn snapshots_root(project_dir: &Path) -> PathBuf {
    project_dir.join(SNAPSHOT_FILES_DIRECTORY)
}

/// The folder holding each content once, shared by every location of the project.
pub(crate) fn blobs_dir(project_dir: &Path) -> PathBuf {
    snapshots_root(project_dir).join(BLOBS_DIRECTORY)
}

/// The folder holding one location's copies and their manifests.
pub(crate) fn location_dir(project_dir: &Path, location_id: Uuid) -> PathBuf {
    snapshots_root(project_dir).join(location_id.to_string())
}

/// The manifest beside a copy, listing the contents it uses.
pub(crate) fn manifest_path(location: &Path, snapshot_id: Uuid) -> PathBuf {
    location.join(format!("{snapshot_id}.{MANIFEST_EXTENSION}"))
}
