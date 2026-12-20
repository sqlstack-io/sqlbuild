//! Durable file steps of a capture: exclusive creation, atomic metadata and directory syncs.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use crate::compute_logs::constants::{METADATA_FILE_NAME, STREAM_FILE_NAMES};

use crate::compute_logs::main::uuid4_hex::uuid4_hex;

/// Open `path` for writing, failing when it exists, as Python's `open(path, "xb")`.
pub(crate) fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// `os.fsync` of a directory, which Python opens read-only.
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

/// Write `metadata.json` through a synced temporary file replaced into place.
pub(crate) fn write_metadata(directory: &Path, json: &str) -> io::Result<()> {
    let temporary = directory.join(format!(".{METADATA_FILE_NAME}.{}.tmp", uuid4_hex()?));
    let result = write_and_replace(&temporary, &directory.join(METADATA_FILE_NAME), json)
        .and_then(|()| sync_directory(directory));
    if temporary.exists() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn write_and_replace(temporary: &Path, destination: &Path, json: &str) -> io::Result<()> {
    let mut file = create_new(temporary)?;
    file.write_all(json.as_bytes())?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(temporary, destination)
}

/// Whether `path` is a symbolic link, without following it.
pub(crate) fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Publish `staging` as `directory` with its streams and metadata, removing it on failure.
pub(crate) fn publish_staged(
    staging: &Path,
    directory: &Path,
    metadata_json: &str,
) -> io::Result<[File; 3]> {
    let mut published: bool = false;
    let result = (|| -> io::Result<[File; 3]> {
        let mut streams: [File; 3] = [
            create_new(&staging.join(STREAM_FILE_NAMES[0]))?,
            create_new(&staging.join(STREAM_FILE_NAMES[1]))?,
            create_new(&staging.join(STREAM_FILE_NAMES[2]))?,
        ];
        write_metadata(staging, metadata_json)?;
        for stream in &mut streams {
            stream.flush()?;
            stream.sync_all()?;
        }
        sync_directory(staging)?;
        std::fs::rename(staging, directory)?;
        published = true;
        if let Some(parent) = directory.parent() {
            sync_directory(parent)?;
        }
        Ok(streams)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(if published { directory } else { staging });
    }
    result
}
