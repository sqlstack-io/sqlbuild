//! A person sees a run's and its member runs' nodes only with view on every current node; an unknown run is refused alike.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::runs::_helpers::lifecycle::person_run_read::person_run_read;
use crate::runs::_helpers::lifecycle::reads::node_changes_in;
use crate::runs::models::RunNodeChanges;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The nodes changed since version `since`, or every node without one; `None` when the run is not in this location and target. Authorization runs first either way.
pub async fn list_person_node_changes(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    (run, since): ((Uuid, &str, Uuid), Option<i64>),
    default_role: DefaultRole,
) -> Result<Option<RunNodeChanges>, ControlError> {
    person_run_read(store, (person, run), default_role, |transaction, run_id| {
        node_changes_in(transaction, (run_id, since))
    })
    .await
}
