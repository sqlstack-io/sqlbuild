//! Atomic launch record writes and pruning of the oldest records.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::replay::constants::{LAUNCH_RECORD_LIMIT, LAUNCH_RECORD_SUFFIX};

use crate::compute_logs::main::uuid4_hex::uuid4_hex;

/// Write `text` to `path` through a hidden temporary sibling replaced into place.
pub(crate) fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(io::Error::other("a launch record path has no directory"));
    };
    fs::create_dir_all(parent)?;
    let name: String = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary: PathBuf = path.with_file_name(format!(".{name}.{}.tmp", uuid4_hex()?));
    let written: io::Result<()> =
        fs::write(&temporary, text.as_bytes()).and_then(|()| fs::rename(&temporary, path));
    let _ = fs::remove_file(&temporary);
    written
}

/// Delete all but the newest `LAUNCH_RECORD_LIMIT` records in `directory`.
pub(crate) fn prune_records(directory: &Path) -> io::Result<()> {
    let mut records: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry: fs::DirEntry = entry?;
        let name: String = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(LAUNCH_RECORD_SUFFIX) {
            continue;
        }
        let metadata: fs::Metadata = fs::metadata(entry.path())?;
        records.push((metadata.modified()?, name, entry.path()));
    }
    records.sort_by(|left, right| right.cmp(left));
    for (_, _, stale) in records.into_iter().skip(LAUNCH_RECORD_LIMIT) {
        let _ = fs::remove_file(stale);
    }
    Ok(())
}
