//! A run's lineage comes from the snapshot each of its runs was pinned to, never the current one.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::person_run_read::person_run_read;
use crate::runs::_helpers::lifecycle::reads::run_edges_in;
use crate::runs::models::RunEdgeRecord;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// `None` when the run is not in this location and target; authorization runs first either way.
pub async fn list_person_run_edges(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<RunEdgeRecord>>, ControlError> {
    person_run_read(store, (person, run), default_role, run_edges_in).await
}
