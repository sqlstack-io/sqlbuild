//! When a location asks for named work next, how it reports a result, and what a failed work request does.

use crate::native_commands::_helpers::command::paths::location_files;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::models::LocationWorkTurn;
use crate::native_commands::types::WatchedFiles;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use std::path::{Path, PathBuf};
use tokio::time::Instant;
/// Whether the project's files are still the ones watched, apart from the `written` files the work itself wrote.
pub(crate) fn files_unchanged(
    root: &Path,
    (rules, (local_files, output_folders), observed): WatchedFiles<'_>,
    written: &[PathBuf],
) -> bool {
    let mut excluded: Vec<PathBuf> = local_files.to_vec();
    excluded.extend_from_slice(written);
    let expected: Vec<PathStamp> = observed
        .iter()
        .filter(|stamp| !written.contains(&root.join(&stamp.relative_path)))
        .cloned()
        .collect();
    location_files(root, rules, (&excluded, output_folders)) == expected
}

/// When to check for named work next: at once after a turn that claimed work, else after the idle interval.
pub(in crate::native_commands) fn next_work_check(
    turn: &LocationWorkTurn,
    now: Instant,
) -> Instant {
    if turn.claimed {
        now
    } else {
        now + LOCATION_WORK_IDLE_POLL
    }
}
