//! Claim priority-ordered work without allowing a blocked page to starve later candidates.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use crate::run_core::runs::models::RunDispatch;
use crate::runs::models::{RunClaim, SqlRunHost};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The next run the scope may start, claimed under `lease`; none when nothing is ready.
pub async fn claim_next_run<'a>(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: impl Into<RunDispatch<'a>>,
) -> Result<Option<RunClaim>, ControlError> {
    crate::run_core::runs::main::execution::claim_next_run::claim_next_run::<SqlRunHost>(
        store, lease, limits, dispatch,
    )
    .await
}
