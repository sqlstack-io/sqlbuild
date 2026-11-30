use std::path::Path;

use crate::project_snapshot::_helpers::stat::{file_identity, stat_times};
use crate::project_snapshot::models::PathStamp;

/// Whether the file at `path`, followed through a link as the walk follows it, still has the size, modification time and identity `stamp` recorded.
#[must_use]
pub fn stamp_unchanged(path: &Path, stamp: &PathStamp) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| {
        metadata.len() == stamp.size
            && stat_times(&metadata).0 == stamp.mtime_ns
            && file_identity(&metadata).map_or(0, |(_, inode)| inode) == stamp.inode
    })
}
