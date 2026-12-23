//! Observe heartbeat loss under the scheduler fence without releasing a live worker's claims.

use crate::runs::models::SqlRunHost;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Mark silent runs unresponsive a few to a writer turn.
pub async fn monitor_runs(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> Result<usize, ControlError> {
    crate::run_core::runs::main::execution::monitor_runs::monitor_runs::<SqlRunHost>(store, lease)
        .await
}
