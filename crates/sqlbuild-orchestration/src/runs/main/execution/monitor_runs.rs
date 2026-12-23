//! Observe heartbeat loss under the scheduler fence without releasing a live worker's claims.

use uuid::Uuid;

use crate::run_core::runs::_helpers::lifecycle::publish_change::publish_change;
use crate::runs::models::{RunChange, RunChangeRequest};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::models::ChangingRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// Mark up to `MONITOR_BATCH_SIZE` silent runs unresponsive, `STALE_RUNS_PER_TURN` to a writer turn; serialized writers make each turn's heartbeat inspection and the facts it records one atomic observation.
pub async fn monitor_runs(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> Result<usize, ControlError> {
    dagnet_server::runs::main::liveness::monitor_runs::monitor_runs(store, lease, mark_unresponsive)
        .await
}
async fn mark_unresponsive(
    transaction: ControlTransaction,
    row: dagnet_store::store::types::Row,
    (run_id, event_id): (Uuid, Uuid),
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let state: ChangingRun = decode_row(row)?;
    let request = RunChangeRequest {
        event_id,
        run_id,
        claim_id: state.worker_instance,
        change: RunChange::Unresponsive,
    };
    publish_change::<crate::runs::models::SqlRunHost>(transaction, (&request, &state), origin).await
}
