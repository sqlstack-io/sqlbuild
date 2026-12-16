//! Each group member's `start_by`, with the zone it is read in: its own, else the group schedule's.

use crate::discovery::_helpers::sources::orchestration_values;
use sqlbuild_discovery::orchestration_files::models::{FilePosition, JobGroupDependencies};
use sqlbuild_orchestration::declarations::models::StartBy;
use std::collections::BTreeMap;

/// Each member's `start_by`, read in the zone written with it, else in `schedule_zone`; refused where it is written when it has neither or names no IANA zone.
#[inline]
pub fn member_deadlines(
    dependencies: &JobGroupDependencies,
    schedule_zone: Option<&str>,
) -> Result<BTreeMap<String, StartBy>, (FilePosition, String)> {
    orchestration_values::member_deadlines(dependencies, schedule_zone)
}

