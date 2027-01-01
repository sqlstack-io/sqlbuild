//! The files `sqb location publish` keeps, as `sqb location-worker serve` does.

use std::path::Path;

use sqlbuild_cache::project_snapshot::main::project_snapshot_rules::project_snapshot_rules;
use sqlbuild_cache::project_snapshot::main::snapshot_project_files::snapshot_project_files;
use sqlbuild_cache::project_snapshot::models::PathStamp;

use dagnet_cli::replay::main::output_file_identities::output_file_identities;

/// The project files a walk observes now; taken before the compile, so a file edited while it runs fails the copy instead of entering it. Drop the location's databases with `without_location_databases` once the connection is resolved.
#[must_use]
pub fn published_file_stamps(project_dir: &Path) -> Vec<PathStamp> {
    snapshot_project_files(
        project_dir,
        &project_snapshot_rules(output_file_identities()),
    )
}
