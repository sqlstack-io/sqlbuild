//! Where snapshot file copies live inside a project.

/// The folder inside the snapshot root holding each file content once, named by its BLAKE3 digest and, on Unix, its mode.
pub(crate) const BLOBS_DIRECTORY: &str = "blobs";
/// The extension of the file beside a copy that lists the contents it uses, one name per line.
pub(crate) const MANIFEST_EXTENSION: &str = "blobs";
/// The prefix of a copy, or of a content file, still being written.
pub(crate) const UNFINISHED_PREFIX: &str = ".unfinished-";
/// How old an unfinished copy or content file must be before pruning removes it, so it never races a publication still writing it.
pub(crate) const UNFINISHED_SECONDS: u64 = 24 * 60 * 60;
