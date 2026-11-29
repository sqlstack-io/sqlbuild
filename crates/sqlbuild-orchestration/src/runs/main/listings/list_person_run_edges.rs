//! A run's lineage comes from the snapshot each of its runs was pinned to, never the current one.

use uuid::Uuid;

use crate::authorization::main::decisions::row_in_target::row_in_target;
use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::reads::run_edges_in;
use crate::runs::models::RunEdgeRecord;
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, TargetRow};

/// `None` when the run is not in this location and target; authorization runs first either way.
pub async fn list_person_run_edges(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, run_id): (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<RunEdgeRecord>>, ControlError> {
    let Some(transaction) = row_in_target(
        store,
        (context, credentials),
        ((location_id, target), TargetRow::Run(run_id)),
        default_role,
    )
    .await?
    else {
        return Ok(None);
    };
    let (transaction, edges) = run_edges_in(transaction, run_id).await?;
    commit(transaction).await?;
    Ok(Some(edges))
}
