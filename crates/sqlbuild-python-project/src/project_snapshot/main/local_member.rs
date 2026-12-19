//! The group member a local build is building, if any.

use crate::project_snapshot::_helpers::snapshot::local_member::member;
use crate::project_snapshot::models::LocalMemberBuild;

/// The member the running build builds as part of a local group build; none for any other build.
#[must_use]
#[inline]
pub fn local_member() -> Option<LocalMemberBuild> {
    member()
}
