//! The group member a local build is building, held for that member's build.

use std::cell::RefCell;

use sqlbuild_core::thread_scope::main::with_thread_value::with_thread_value;

use crate::project_snapshot::models::LocalMemberBuild;

thread_local! {
    /// Per thread, since a local group build runs one member at a time on the thread that runs its build.
    static LOCAL_MEMBER: RefCell<Option<LocalMemberBuild>> = const { RefCell::new(None) };
}

/// Run `run` as `member`'s build, restoring what was held before.
pub(crate) fn with_member<T>(member: LocalMemberBuild, run: impl FnOnce() -> T) -> T {
    with_thread_value(&LOCAL_MEMBER, Some(member), run)
}

/// The member the running build builds; none outside a local group build.
pub(crate) fn member() -> Option<LocalMemberBuild> {
    LOCAL_MEMBER.with(|current| current.borrow().clone())
}
