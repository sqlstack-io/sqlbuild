//! Each group member's `not_before`, with the zone it is read in: its own, else the group schedule's.

use crate::discovery::_helpers::sources::orchestration_values;
use sqlbuild_discovery::orchestration_files::models::{FilePosition, JobGroupDependencies};
use sqlbuild_orchestration::declarations::models::StartBy;
use std::collections::BTreeMap;

/// Each member's `not_before`, read as `member_deadlines` reads `start_by`.
#[inline]
pub fn member_floors(
    dependencies: &JobGroupDependencies,
    schedule_zone: Option<&str>,
) -> Result<BTreeMap<String, StartBy>, (FilePosition, String)> {
    orchestration_values::member_floors(dependencies, schedule_zone)
}
