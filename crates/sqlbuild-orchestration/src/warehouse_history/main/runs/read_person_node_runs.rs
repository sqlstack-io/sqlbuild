//! A node's run history needs view on every current node, as each run's node list does.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::runs::models::NodeRunRecord;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::warehouse_history::_helpers::node_runs::node_runs_in;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The runs that built one node in this target, newest first; a key no run built returns an empty list.
pub async fn read_person_node_runs(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, node_key): (Uuid, &str, &str),
    (limit, default_role): (u32, DefaultRole),
) -> Result<Vec<NodeRunRecord>, ControlError> {
    let runs = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, _| node_runs_in(transaction, (location_id, target, node_key), limit),
    )
    .await?;
    Ok(runs)
}
