//! Build one member of a job group built locally, told how its upstream members' nodes ended.

use crate::project_snapshot::_helpers::snapshot::local_member::with_member;
use crate::project_snapshot::models::LocalMemberBuild;

/// Run `run`, a local group member's build, with `member`'s upstream outcomes and selection, as a worker hands them to a server member's build.
#[inline]
pub fn with_local_member<T>(member: LocalMemberBuild, run: impl FnOnce() -> T) -> T {
    with_member(member, run)
}
