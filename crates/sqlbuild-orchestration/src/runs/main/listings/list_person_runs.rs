//! Metadata reads hold live permission checks and results in the same transaction.

use crate::runs::types::RunsListing;
use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::models::RunRecord;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

pub async fn list_person_runs(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, listing): (Uuid, &str, RunsListing),
    default_role: DefaultRole,
) -> Result<Vec<RunRecord>, ControlError> {
    let runs = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction| list_runs_in(transaction, (location_id, target), listing),
    )
    .await?;
    Ok(runs)
}
