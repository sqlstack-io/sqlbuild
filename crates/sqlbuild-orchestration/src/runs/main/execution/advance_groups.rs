//! Resume virtual parents independently of launcher capacity or process restarts; a group whose snapshot can't be read fails on its own.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use crate::run_core::runs::models::RunDispatch;
use crate::runs::models::SqlRunHost;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Advance the scope's running groups, a writer turn per page of members.
pub async fn advance_groups<'a>(
    store: &ControlStore,
    lease: &SchedulerLease,
    groups: (&BTreeMap<String, NonZeroU32>, impl Into<RunDispatch<'a>>),
) -> Result<(), ControlError> {
    crate::run_core::runs::main::execution::advance_groups::advance_groups::<SqlRunHost>(
        store, lease, groups,
    )
    .await
}
