//! Contents stored once by digest, linked into each copy that holds them.

use std::fs::Permissions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::snapshot_files::constants::UNFINISHED_PREFIX;

/// Store `bytes` with the mode of `permissions` once and return its name, the content's digest and, on Unix, that mode; an existing one is reused.
pub(crate) fn store_blob(
    blobs: &Path,
    bytes: &[u8],
    permissions: &Permissions,
) -> std::io::Result<String> {
    let name: String = blob_name(blake3::hash(bytes).to_hex().as_str(), permissions);
    let blob: PathBuf = blobs.join(&name);
    if !blob.exists() {
        let unfinished: PathBuf = blobs.join(format!("{UNFINISHED_PREFIX}{}", Uuid::new_v4()));
        std::fs::write(&unfinished, bytes)?;
        keep_mode(&unfinished, permissions)?;
        std::fs::rename(&unfinished, &blob)?;
    }
    Ok(name)
}

/// Link the stored content into a copy; where the file system can't link it, as across file systems, past its link limit or after pruning removed the content, write `bytes` instead.
pub(crate) fn place_blob(
    blob: &Path,
    (bytes, permissions): (&[u8], &Permissions),
    destination: &Path,
) -> std::io::Result<()> {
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
            std::fs::write(destination, bytes)?;
            keep_mode(destination, permissions)
        }
        linked => linked,
    }
}

/// A content shared only by files with one mode, since every link to it has the same mode.
#[cfg(unix)]
fn blob_name(digest: &str, permissions: &Permissions) -> String {
    use std::os::unix::fs::PermissionsExt;
    format!("{digest}-{:o}", permissions.mode() & 0o777)
}

/// A content named by its digest; Windows keeps no mode a copy needs.
#[cfg(not(unix))]
fn blob_name(digest: &str, _permissions: &Permissions) -> String {
    digest.to_owned()
}

/// Give a written content its source's mode, so a private file stays private and a script stays executable.
#[cfg(unix)]
fn keep_mode(path: &Path, permissions: &Permissions) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, Permissions::from_mode(permissions.mode() & 0o777))
}

/// Leave a written content writable; a read-only file is one Windows can't later prune.
#[cfg(not(unix))]
fn keep_mode(_path: &Path, _permissions: &Permissions) -> std::io::Result<()> {
    Ok(())
}
