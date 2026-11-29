//! Contents stored once by digest, linked into each copy that holds them.

use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::constants::UNFINISHED_PREFIX;

/// Store `bytes` once under its digest and return the digest; an existing content is reused.
pub(crate) fn store_blob(blobs: &Path, bytes: &[u8]) -> std::io::Result<String> {
    let digest: String = blake3::hash(bytes).to_hex().to_string();
    let blob: PathBuf = blobs.join(&digest);
    if !blob.exists() {
        let unfinished: PathBuf = blobs.join(format!("{UNFINISHED_PREFIX}{}", Uuid::new_v4()));
        std::fs::write(&unfinished, bytes)?;
        std::fs::rename(&unfinished, &blob)?;
    }
    Ok(digest)
}

/// Link the stored content into a copy; when linking fails, as across file systems or after pruning removed the content, write `bytes` instead.
pub(crate) fn place_blob(blob: &Path, bytes: &[u8], destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::hard_link(blob, destination).is_ok() {
        return Ok(());
    }
    std::fs::write(destination, bytes)
}
