//! A run's lost-run blocks need view on every current node, as its node list does.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::takeovers::lost_run_blocks;
use crate::runs::models::{LostRunBlocks, StaleClaimTimeout};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_history::_helpers::run_recall::run_read;

/// The lost runs still blocking nodes the run failed with `R015`, and the nodes it still blocks if it is lost itself, with when each block clears under `limit`; `None` when the run is not in this location and target.
pub async fn read_person_lost_run_blocks(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    (default_role, limit): (DefaultRole, StaleClaimTimeout),
) -> Result<Option<LostRunBlocks>, ControlError> {
    let (_, target, run_id) = run;
    run_read(
        store,
        credentials,
        (run, default_role, None),
        async |transaction, _| lost_run_blocks(transaction, (run_id, target, limit)).await,
    )
    .await
}
