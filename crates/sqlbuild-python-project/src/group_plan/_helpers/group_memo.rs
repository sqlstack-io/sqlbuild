//! The running group plan's shared work, held on its thread for the length of the call.

use std::cell::RefCell;

use crate::group_plan::models::JobGroupShared;

thread_local! {
    /// The running group plan's shared work; `None` outside one.
    pub(crate) static GROUP_PLAN: RefCell<Option<JobGroupShared>> = const { RefCell::new(None) };
}
