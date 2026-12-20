//! Where snapshot file copies live inside a project.

/// The folder, relative to the project, that holds each location's copies and the shared file contents.
pub(crate) const SNAPSHOT_FILES_DIRECTORY: &str = ".sqlbuild/snapshots";
/// The stamped file kinds a location walk records with their contents: files and links to files.
pub(crate) const CONTENT_KINDS: [&str; 2] = ["f", "fl"];
/// The env file a project loads by default; a copy never holds it, since a member reads the location's current one.
pub(crate) const DEFAULT_ENV_FILE: &str = ".env";
/// The least time between two prunes of one location's copies.
pub(crate) const PRUNE_INTERVAL_SECONDS: u64 = 60 * 60;
/// Days a copy stays after its snapshot was last published or run, unless `[retention] snapshot_files_days` says otherwise.
pub const DEFAULT_SNAPSHOT_FILES_DAYS: u16 = 7;
