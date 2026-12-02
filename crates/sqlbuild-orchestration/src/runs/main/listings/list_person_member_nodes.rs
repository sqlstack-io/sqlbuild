//! A person sees a run's and its member runs' nodes only with view on every current node; an unknown run is refused alike.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::person_run_read::person_run_read;
use crate::runs::_helpers::lifecycle::reads::member_nodes_in;
use crate::runs::models::RunNodesRecord;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// `None` when the run is not in this location and target; authorization runs first either way.
pub async fn list_person_member_nodes(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<RunNodesRecord>>, ControlError> {
    person_run_read(store, (person, run), default_role, member_nodes_in).await
}
