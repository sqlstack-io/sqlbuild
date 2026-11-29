//! Where snapshot file copies live inside a project.

/// The folder, relative to the project, that holds every snapshot's copy, its manifest and the shared file contents.
pub(crate) const SNAPSHOT_FILES_DIRECTORY: &str = ".sqlbuild/snapshots";
/// The folder inside [`SNAPSHOT_FILES_DIRECTORY`] holding each file content once, named by its SHA-256.
pub(crate) const BLOBS_DIRECTORY: &str = "blobs";
/// The env file a project loads by default; a copy never holds it, since a member reads the location's current one.
pub(crate) const DEFAULT_ENV_FILE: &str = ".env";
