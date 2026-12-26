//! Live view permission over the whole target and its recorded maintenance history.

use crate::authorization::models::Action;
use uuid::Uuid;

use crate::warehouse_history::_helpers::maintenance::maintenance_history;
use crate::warehouse_history::models::{MaintenanceHistory, MaintenanceQuery};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::listing_read::listing_read;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn read_person_maintenance(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target, options): (Uuid, &str, &MaintenanceQuery),
    default_role: DefaultRole,
) -> Result<MaintenanceHistory, ControlError> {
    let history = listing_read::<Action, _, _>(
        store,
        (credentials, default_role),
        (location_id, target),
        |transaction, _| {
            maintenance_history(
                transaction,
                (location_id, target),
                (options.node.as_deref(), options.limit.unwrap_or(100)),
            )
        },
    )
    .await?;
    Ok(history)
}
