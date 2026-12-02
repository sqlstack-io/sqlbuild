//! The files a location's local databases occupy, which neither the watch nor a snapshot's file copy holds.

use std::path::{Path, PathBuf};

use sqlbuild_cache::project_snapshot::main::pathlib_path::pathlib_path;
use sqlbuild_rules::project_tree::main::project_real_path::project_real_path;

/// Each database `files` names under `root`, as authored and as resolved, with its WAL, shared-memory and journal files.
#[must_use]
pub fn location_database_files(root: &Path, files: Vec<String>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for file in files {
        let authored = pathlib_path(&root.join(file));
        let resolved = project_real_path(&authored);
        for path in [authored, resolved] {
            for suffix in ["", ".wal", "-wal", "-shm", "-journal"] {
                let mut file = path.as_os_str().to_os_string();
                file.push(suffix);
                paths.push(PathBuf::from(file));
            }
        }
    }
    paths
}
