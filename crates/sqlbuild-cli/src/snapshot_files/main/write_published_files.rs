//! `sqb location publish` keeps the files it just published, as `sqb location serve` does.

use std::path::Path;

use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::location_watch;
use crate::snapshot_files::main::write_snapshot_files::write_snapshot_files;

/// Copy the project files a location walk observes now into the location's copy of `snapshot_id`.
pub fn write_published_files(
    project_dir: &Path,
    (location_id, snapshot_id): (Uuid, Uuid),
) -> std::io::Result<()> {
    let stamps = location_watch(project_dir).observed.0;
    write_snapshot_files(project_dir, (location_id, snapshot_id), &stamps)
}
