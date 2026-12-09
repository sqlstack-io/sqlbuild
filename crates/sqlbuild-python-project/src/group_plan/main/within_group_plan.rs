//! Run one group plan with the work its members share computed once, and dropped when it returns.

use sqlbuild_core::thread_scope::main::with_thread_value::with_thread_value;

use crate::group_plan::_helpers::group_memo::GROUP_PLAN;
use crate::group_plan::models::JobGroupShared;

/// Run `run`, which plans each member of one group, sharing between them the work that is the same for each.
pub fn within_group_plan<T>(run: impl FnOnce() -> T) -> T {
    with_thread_value(&GROUP_PLAN, Some(JobGroupShared::default()), run)
}
