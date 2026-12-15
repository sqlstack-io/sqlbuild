//! Metadata reads hold live permission checks and results in the same transaction.

use crate::runs::types::RunsListing;
use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::_helpers::lifecycle::withheld_vars::{reads_variable_values, shown_run};
use crate::runs::models::RunListing;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

pub async fn list_person_runs(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, listing): (Uuid, &str, RunsListing),
    default_role: DefaultRole,
) -> Result<RunListing, ControlError> {
    let runs = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction| async move {
            let (transaction, values) =
                reads_variable_values(transaction, credentials, (location_id, target)).await?;
            let (transaction, mut runs) =
                list_runs_in(transaction, (location_id, target), listing).await?;
            runs.runs = runs
                .runs
                .into_iter()
                .map(|run| shown_run(run, values))
                .collect();
            Ok((transaction, runs))
        },
    )
    .await?;
    Ok(runs)
}
