//! Build one job group locally as its server run builds it, member by member.

use pyo3::prelude::{PyResult, Python};
use sqlbuild_orchestration::snapshots::models::SnapshotInput;

use crate::project_snapshot::_helpers::snapshot::local_group::run_group;
use crate::project_snapshot::models::LocalMemberBuild;

/// Build the group `argv`'s one selector token names, alone or narrowed, as its server run builds it over `input`, the project's planning snapshot: each member's own command run by `run_member`, told how its upstream members' nodes ended, under each member's `on_failure`. Returns the group's exit code, or `None` when the selection names no single group, which builds as one build.
#[inline]
pub fn run_local_group(
    py: Python<'_>,
    command: (&[String], (&[String], &[String])),
    input: &SnapshotInput,
    run_member: &mut dyn FnMut(Vec<String>, LocalMemberBuild) -> PyResult<i32>,
) -> PyResult<Option<i32>> {
    run_group(py, command, input, run_member)
}
