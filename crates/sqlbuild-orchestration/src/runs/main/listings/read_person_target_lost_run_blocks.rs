//! The lost runs blocking nodes on a target need live view over the whole target, as its maintenance history does.

use uuid::Uuid;

use crate::run_core::lost_runs::models::{LostRunBlock, StaleClaimTimeout};
use crate::run_core::runs::main::lifecycle::target_lost_run_blocks::target_lost_run_blocks;
use crate::snapshots::main::reads::listing_read::listing_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Every lost run in location `location_id` still blocking nodes on `target`, with when each block clears under `limit`, the oldest loss first.
pub async fn read_person_target_lost_run_blocks(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    (default_role, limit): (DefaultRole, StaleClaimTimeout),
) -> Result<Vec<LostRunBlock>, ControlError> {
    listing_read(
        store,
        (credentials, default_role),
        (location_id, target),
        |transaction, _| {
            target_lost_run_blocks::<crate::runs::models::RunChange>(
                transaction,
                (location_id, target, limit),
            )
        },
    )
    .await
}
