//! `sqb location publish` keeps the files it just published, as `sqb location serve` does.

use std::path::Path;

use sqlbuild_cache::project_snapshot::main::project_snapshot_rules::project_snapshot_rules;
use sqlbuild_cache::project_snapshot::main::snapshot_project_files::snapshot_project_files;
use uuid::Uuid;

use crate::replay::main::output_file_identities::output_file_identities;
use crate::snapshot_files::main::write_snapshot_files::write_snapshot_files;

/// Copy the project files a walk observes now into the location's copy of `snapshot_id`.
pub fn write_published_files(
    project_dir: &Path,
    (location_id, snapshot_id): (Uuid, Uuid),
) -> std::io::Result<()> {
    let rules = project_snapshot_rules(output_file_identities());
    let stamps = snapshot_project_files(project_dir, &rules);
    write_snapshot_files(project_dir, (location_id, snapshot_id), &stamps)
}
