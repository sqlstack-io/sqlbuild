//! Where snapshot file copies live inside a project.

/// The folder, relative to the project, that holds each location's copies and the shared file contents.
pub(crate) const SNAPSHOT_FILES_DIRECTORY: &str = ".sqlbuild/snapshots";
/// The folder inside [`SNAPSHOT_FILES_DIRECTORY`] holding each file content once, named by its BLAKE3 digest and, on Unix, its mode.
pub(crate) const BLOBS_DIRECTORY: &str = "blobs";
/// The extension of the file beside a copy that lists the contents it uses, one name per line.
pub(crate) const MANIFEST_EXTENSION: &str = "blobs";
/// The stamped file kinds a location walk records with their contents: files and links to files.
pub(crate) const CONTENT_KINDS: [&str; 2] = ["f", "fl"];
/// The prefix of a copy, or of a content file, still being written.
pub(crate) const UNFINISHED_PREFIX: &str = ".unfinished-";
/// The env file a project loads by default; a copy never holds it, since a member reads the location's current one.
pub(crate) const DEFAULT_ENV_FILE: &str = ".env";
/// How old an unfinished copy or content file must be before pruning removes it, so it never races a publication still writing it.
pub(crate) const UNFINISHED_SECONDS: u64 = 24 * 60 * 60;
/// The least time between two prunes of one location's copies.
pub(crate) const PRUNE_INTERVAL_SECONDS: u64 = 60 * 60;
/// Days a copy stays after its snapshot was last published or run, unless `[retention] snapshot_files_days` says otherwise.
pub const DEFAULT_SNAPSHOT_FILES_DAYS: u16 = 7;
