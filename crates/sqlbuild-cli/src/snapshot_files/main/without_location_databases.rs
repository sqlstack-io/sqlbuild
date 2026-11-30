//! Leave a location's local database files out of the files `sqb location publish` keeps, as the serve watch does.

use std::path::Path;

use sqlbuild_cache::project_snapshot::models::PathStamp;

use crate::native_commands::_helpers::command::paths::{
    exclude_location_files, location_database_files,
};

/// `stamps` without the connection's database `files` and their journal and WAL files, which a worker reads from the location's project, never from a copy.
#[must_use]
pub fn without_location_databases(
    project_dir: &Path,
    stamps: Vec<PathStamp>,
    files: Vec<String>,
) -> Vec<PathStamp> {
    exclude_location_files(
        stamps,
        project_dir,
        &location_database_files(project_dir, files),
    )
}
