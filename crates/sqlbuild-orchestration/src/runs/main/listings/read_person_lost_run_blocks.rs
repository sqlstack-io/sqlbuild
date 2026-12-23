//! A run's lost-run blocks need view on every current node, as its node list does.

use uuid::Uuid;

use crate::run_core::lost_runs::models::{LostRunBlocks, StaleClaimTimeout};
use crate::run_core::runs::main::lifecycle::lost_run_blocks::lost_run_blocks;
use crate::runs::_helpers::lifecycle::person_run_read::person_run_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The lost runs still blocking nodes the run failed with `R015`, and the nodes it still blocks if it is lost itself, with when each block clears under `limit`; `None` when the run is not in this location and target.
pub async fn read_person_lost_run_blocks(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    (default_role, limit): (DefaultRole, StaleClaimTimeout),
) -> Result<Option<LostRunBlocks>, ControlError> {
    let (_, target, _) = run;
    person_run_read(
        store,
        (credentials, run),
        default_role,
        async |transaction, run_id| {
            lost_run_blocks::<crate::runs::models::RunChange>(transaction, (run_id, target, limit))
                .await
        },
    )
    .await
}
