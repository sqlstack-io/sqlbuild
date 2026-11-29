//! Contents stored once by digest, linked into each copy that holds them.

use std::io::ErrorKind;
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

/// Link the stored content into a copy; where the file system can't link it, as across file systems, past its link limit or after pruning removed the content, write `bytes` instead.
pub(crate) fn place_blob(blob: &Path, bytes: &[u8], destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::hard_link(blob, destination) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::CrossesDevices
                    | ErrorKind::TooManyLinks
                    | ErrorKind::NotFound
                    | ErrorKind::Unsupported
                    | ErrorKind::PermissionDenied
            ) =>
        {
            std::fs::write(destination, bytes)
        }
        linked => linked,
    }
}
