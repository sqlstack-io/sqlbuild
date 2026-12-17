//! Whether this thread is planning a group's members.

use crate::group_plan::_helpers::group_memo::GROUP_PLAN;

/// True while [`within_group_plan`](super::within_group_plan::within_group_plan) runs on this thread.
#[must_use]
pub fn in_group_plan() -> bool {
    GROUP_PLAN.with(|shared| shared.borrow().is_some())
}
