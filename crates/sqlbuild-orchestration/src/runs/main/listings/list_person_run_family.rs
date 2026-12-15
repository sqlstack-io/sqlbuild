//! Metadata reads hold live permission checks and results in the same transaction.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::_helpers::lifecycle::reads::run_family_in;
use crate::runs::_helpers::lifecycle::withheld_vars::{reads_variable_values, shown_run};
use crate::runs::models::RunFamily;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// A run and the runs its page shows beside it, changed since version `since`, or all of them without one; `None` when the run is not in this location and target. Authorization runs first either way.
pub async fn list_person_run_family(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target, run_id), since): ((Uuid, &str, Uuid), Option<i64>),
    default_role: DefaultRole,
) -> Result<Option<RunFamily>, ControlError> {
    listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction| async move {
            let (transaction, values) =
                reads_variable_values(transaction, credentials, (location_id, target)).await?;
            let (transaction, mut family) =
                run_family_in(transaction, (location_id, target), (run_id, since)).await?;
            if let Some(family) = &mut family {
                family.runs = std::mem::take(&mut family.runs)
                    .into_iter()
                    .map(|run| shown_run(run, values))
                    .collect();
            }
            Ok((transaction, family))
        },
    )
    .await
}
